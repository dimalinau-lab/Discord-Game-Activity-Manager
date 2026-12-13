use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::sync::mpsc::{self, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use serde_json::json;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IpcStatus {
    pub connected: bool,
    pub pipe_index: Option<u8>,
    pub available_pipes: Vec<u8>,
}

/// Сканирует активные именованные каналы `\\.\pipe\discord-ipc-*` без открытия соединения.
pub fn scan_available_ipc_pipes() -> Vec<u8> {
    #[cfg(windows)]
    {
        let mut pipes = Vec::new();
        if let Ok(entries) = std::fs::read_dir(r"\\.\pipe\") {
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    if let Some(idx) = parse_ipc_pipe_name(name) {
                        pipes.push(idx);
                    }
                }
            }
        }
        pipes.sort_unstable();
        pipes.dedup();
        pipes
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

pub fn parse_ipc_pipe_name(name: &str) -> Option<u8> {
    let suffix = name.strip_prefix("discord-ipc-")?;
    let idx: u8 = suffix.parse().ok()?;
    if idx < 10 {
        Some(idx)
    } else {
        None
    }
}

enum IpcCommand {
    SetActivity {
        app_id: String,
        details: String,
        state: String,
        pid: Option<u32>,
    },
    EnsureConnected {
        app_id: String,
        details: String,
        state: String,
        pid: Option<u32>,
    },
    Clear,
    ClearIf {
        pid: Option<u32>,
        app_id: String,
    },
    ClearAndAck(SyncSender<()>),
}

/// Асинхронный клиент Discord Rich Presence: все операции named pipe выполняются в фоновом потоке,
/// чтобы клики по интерфейсу не вызывали подвисаний UI.
#[derive(Clone)]
pub struct DiscordIpc {
    tx: Sender<IpcCommand>,
    status: Arc<Mutex<IpcStatus>>,
}

struct IpcWorker {
    pipe: Option<File>,
    current_app_id: Option<String>,
    current_pid: Option<u32>,
    status: Arc<Mutex<IpcStatus>>,
}

impl DiscordIpc {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<IpcCommand>();
        let status = Arc::new(Mutex::new(IpcStatus::default()));
        let worker_status = Arc::clone(&status);
        thread::spawn(move || {
            let mut worker = IpcWorker {
                pipe: None,
                current_app_id: None,
                current_pid: None,
                status: worker_status,
            };
            while let Ok(mut cmd) = rx.recv() {
                // Схлопываем очередь до последней актуальной команды, но сохраняем ClearAndAck
                while let Ok(next) = rx.try_recv() {
                    if let IpcCommand::ClearAndAck(ack) = cmd {
                        worker.clear_activity();
                        let _ = ack.send(());
                    }
                    cmd = next;
                }
                match cmd {
                    IpcCommand::SetActivity {
                        app_id,
                        details,
                        state,
                        pid,
                    } => worker.set_activity(&app_id, &details, &state, pid),
                    IpcCommand::EnsureConnected {
                        app_id,
                        details,
                        state,
                        pid,
                    } => worker.ensure_connected(&app_id, &details, &state, pid),
                    IpcCommand::Clear => worker.clear_activity(),
                    IpcCommand::ClearIf { pid, app_id } => {
                        if should_clear_session(
                            worker.current_pid,
                            worker.current_app_id.as_deref(),
                            pid,
                            &app_id,
                        ) {
                            worker.clear_activity();
                        }
                    }
                    IpcCommand::ClearAndAck(ack) => {
                        worker.clear_activity();
                        let _ = ack.send(());
                    }
                }
            }
        });
        Self { tx, status }
    }

    pub fn status(&self) -> IpcStatus {
        let mut snapshot = self
            .status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        snapshot.available_pipes = scan_available_ipc_pipes();
        snapshot
    }

    pub fn set_activity(&mut self, app_id: &str, details: &str, state: &str, pid: Option<u32>) {
        if app_id.is_empty() {
            return;
        }
        let _ = self.tx.send(IpcCommand::SetActivity {
            app_id: app_id.to_string(),
            details: details.to_string(),
            state: state.to_string(),
            pid,
        });
    }

    pub fn ensure_activity(&mut self, app_id: &str, details: &str, state: &str, pid: Option<u32>) {
        if app_id.is_empty() {
            return;
        }
        let _ = self.tx.send(IpcCommand::EnsureConnected {
            app_id: app_id.to_string(),
            details: details.to_string(),
            state: state.to_string(),
            pid,
        });
    }

    pub fn clear_activity(&mut self) {
        let _ = self.tx.send(IpcCommand::Clear);
    }

    pub fn clear_activity_for(&mut self, pid: Option<u32>, app_id: &str) {
        let _ = self.tx.send(IpcCommand::ClearIf {
            pid,
            app_id: app_id.to_string(),
        });
    }

    pub fn clear_activity_and_wait(&self, timeout: Duration) {
        let (ack_tx, ack_rx) = mpsc::sync_channel(1);
        if self.tx.send(IpcCommand::ClearAndAck(ack_tx)).is_ok() {
            let _ = ack_rx.recv_timeout(timeout);
        }
    }
}

impl IpcWorker {
    fn connect(&mut self, app_id: &str) -> bool {
        self.disconnect();

        for i in 0..10 {
            let pipe_name = format!(r"\\.\pipe\discord-ipc-{}", i);
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .open(&pipe_name);

            if let Ok(mut pipe) = file {
                let handshake = json!({
                    "v": 1,
                    "client_id": app_id
                })
                .to_string();

                if Self::write_frame(&mut pipe, 0, &handshake).is_ok() {
                    let mut header = [0u8; 8];
                    if pipe.read_exact(&mut header).is_ok() {
                        let len =
                            u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
                        let mut buf = vec![0u8; len];
                        let _ = pipe.read_exact(&mut buf);
                        self.pipe = Some(pipe);
                        self.current_app_id = Some(app_id.to_string());
                        if let Ok(mut st) = self.status.lock() {
                            st.connected = true;
                            st.pipe_index = Some(i as u8);
                        }
                        return true;
                    }
                }
            }
        }
        false
    }

    fn write_frame(pipe: &mut File, op: u32, payload: &str) -> std::io::Result<()> {
        let bytes = payload.as_bytes();
        let len = bytes.len() as u32;
        pipe.write_all(&op.to_le_bytes())?;
        pipe.write_all(&len.to_le_bytes())?;
        pipe.write_all(bytes)?;
        pipe.flush()?;
        Ok(())
    }

    fn set_activity(&mut self, app_id: &str, details: &str, state: &str, pid: Option<u32>) {
        if app_id.is_empty() {
            return;
        }

        if (self.current_app_id.as_deref() != Some(app_id) || self.pipe.is_none())
            && !self.connect(app_id)
        {
            return;
        }

        if let Some(ref mut pipe) = self.pipe {
            let start_ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);

            let process_pid = pid.unwrap_or_else(std::process::id);
            self.current_pid = Some(process_pid);

            let payload = json!({
                "cmd": "SET_ACTIVITY",
                "args": {
                    "pid": process_pid,
                    "activity": {
                        "details": details,
                        "state": state,
                        "timestamps": {
                            "start": start_ts
                        },
                        "instance": true
                    }
                },
                "nonce": format!("{}", start_ts)
            })
            .to_string();

            if Self::write_frame(pipe, 1, &payload).is_ok() {
                let mut header = [0u8; 8];
                if pipe.read_exact(&mut header).is_ok() {
                    let len =
                        u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
                    let mut buf = vec![0u8; len];
                    if pipe.read_exact(&mut buf).is_err() {
                        self.disconnect();
                    }
                } else {
                    self.disconnect();
                }
            } else {
                self.disconnect();
            }
        }
    }

    fn ensure_connected(&mut self, app_id: &str, details: &str, state: &str, pid: Option<u32>) {
        if self.pipe.is_some() && self.current_app_id.as_deref() == Some(app_id) {
            return;
        }
        self.set_activity(app_id, details, state, pid);
    }

    fn clear_activity(&mut self) {
        if let Some(ref mut pipe) = self.pipe {
            let payload = json!({
                "cmd": "SET_ACTIVITY",
                "args": {
                    "pid": std::process::id(),
                    "activity": null
                },
                "nonce": "clear"
            })
            .to_string();

            let _ = Self::write_frame(pipe, 1, &payload);
        }
        self.disconnect();
    }

    fn disconnect(&mut self) {
        self.pipe = None;
        self.current_app_id = None;
        self.current_pid = None;
        if let Ok(mut st) = self.status.lock() {
            st.connected = false;
            st.pipe_index = None;
        }
    }
}

fn should_clear_session(
    active_pid: Option<u32>,
    active_app_id: Option<&str>,
    target_pid: Option<u32>,
    target_app_id: &str,
) -> bool {
    if let Some(pid) = target_pid {
        return active_pid == Some(pid);
    }
    !target_app_id.is_empty() && active_app_id == Some(target_app_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_ipc_pipe_names() {
        assert_eq!(parse_ipc_pipe_name("discord-ipc-0"), Some(0));
        assert_eq!(parse_ipc_pipe_name("discord-ipc-9"), Some(9));
        assert_eq!(parse_ipc_pipe_name("discord-ipc-10"), None);
        assert_eq!(parse_ipc_pipe_name("other-pipe"), None);
    }

    #[test]
    fn conditional_clear_does_not_wipe_newer_session() {
        assert!(should_clear_session(Some(101), Some("app1"), Some(101), "app1"));
        assert!(!should_clear_session(Some(202), Some("app2"), Some(101), "app1"));
        assert!(!should_clear_session(Some(202), Some("app1"), Some(101), "app1"));
        assert!(should_clear_session(Some(101), Some("app1"), None, "app1"));
        assert!(!should_clear_session(Some(101), Some("app2"), None, "app1"));
    }
}

