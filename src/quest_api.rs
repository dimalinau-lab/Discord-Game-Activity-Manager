use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime};
use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use chrono::{DateTime, Utc};
use eframe::egui;
use serde_json::Value;

pub const DISCORD_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) discord/1.0.9267 Chrome/128.0.6613.186 Electron/32.2.8 Safari/537.36";

fn discord_super_properties() -> &'static str {
    static SUPER_PROPS: OnceLock<String> = OnceLock::new();
    SUPER_PROPS.get_or_init(|| {
        let props = serde_json::json!({
            "os": "Windows",
            "browser": "Discord Client",
            "release_channel": "stable",
            "client_version": "1.0.9267",
            "os_version": "10.0.22631",
            "os_arch": "x64",
            "app_arch": "x64",
            "system_locale": "ru-RU",
            "has_client_mods": false,
            "browser_user_agent": DISCORD_USER_AGENT,
            "browser_version": "32.2.8",
            "client_build_number": 500000,
            "native_build_number": 65000,
            "client_event_source": null
        });
        BASE64.encode(props.to_string())
    })
}

fn apply_discord_headers(req: ureq::Request, token: &str) -> ureq::Request {
    req.set("Authorization", token)
        .set("User-Agent", DISCORD_USER_AGENT)
        .set("X-Super-Properties", discord_super_properties())
        .set("X-Discord-Locale", "ru")
        .set("Origin", "https://discord.com")
        .set("Referer", "https://discord.com/channels/@me")
}

#[repr(C)]
struct DataBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        p_data_in: *const DataBlob,
        sz_data_descr: *const u16,
        p_optional_entropy: *const DataBlob,
        pv_reserved: *mut std::ffi::c_void,
        p_prompt_struct: *mut std::ffi::c_void,
        dw_flags: u32,
        p_data_out: *mut DataBlob,
    ) -> i32;
    fn CryptUnprotectData(
        p_data_in: *const DataBlob,
        ppsz_data_descr: *mut *mut u16,
        p_optional_entropy: *const DataBlob,
        pv_reserved: *mut std::ffi::c_void,
        p_prompt_struct: *mut std::ffi::c_void,
        dw_flags: u32,
        p_data_out: *mut DataBlob,
    ) -> i32;
    fn LocalFree(h_mem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
}

const DPAPI_PREFIX: &str = "dpapi:";
const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

fn dpapi_protect(plaintext: &[u8]) -> Option<Vec<u8>> {
    let in_blob = DataBlob {
        cb_data: plaintext.len() as u32,
        pb_data: plaintext.as_ptr() as *mut u8,
    };
    let mut out_blob = DataBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };
    unsafe {
        if CryptProtectData(
            &in_blob,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        ) != 0
        {
            let bytes =
                std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec();
            LocalFree(out_blob.pb_data as *mut std::ffi::c_void);
            Some(bytes)
        } else {
            None
        }
    }
}

fn dpapi_unprotect(ciphertext: &[u8]) -> Option<Vec<u8>> {
    let in_blob = DataBlob {
        cb_data: ciphertext.len() as u32,
        pb_data: ciphertext.as_ptr() as *mut u8,
    };
    let mut out_blob = DataBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };
    unsafe {
        if CryptUnprotectData(
            &in_blob,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        ) != 0
        {
            let bytes =
                std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec();
            LocalFree(out_blob.pb_data as *mut std::ffi::c_void);
            Some(bytes)
        } else {
            None
        }
    }
}

/// Шифрует токен через Windows DPAPI + Base64 с префиксом `dpapi:` для хранения в `settings.json`.
pub fn encrypt_token_for_storage(token: &str) -> Option<String> {
    let normalized = normalize_token_input(token);
    if normalized.is_empty() {
        return None;
    }
    let protected = dpapi_protect(normalized.as_bytes())?;
    Some(format!("{}{}", DPAPI_PREFIX, BASE64.encode(protected)))
}

/// Расшифровывает токен из `settings.json` (поддерживает `dpapi:...` и обратную совместимость с открытым текстом).
pub fn decrypt_token_from_storage(stored: &str) -> Option<String> {
    let trimmed = stored.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(b64) = trimmed.strip_prefix(DPAPI_PREFIX) {
        let raw = BASE64.decode(b64.trim()).ok()?;
        let plain = dpapi_unprotect(&raw)?;
        let text = String::from_utf8(plain).ok()?;
        let normalized = normalize_token_input(&text);
        (!normalized.is_empty()).then_some(normalized)
    } else {
        let normalized = normalize_token_input(trimmed);
        (!normalized.is_empty()).then_some(normalized)
    }
}

/// Переключатель чтения токена из локального Electron-клиента Discord.
pub const ENABLE_ELECTRON_TOKEN_EXTRACT: bool = true;

/// Извлечение токена Discord из зашифрованного локального хранилища Windows (DPAPI + AES-GCM)
pub fn extract_discord_token() -> Option<String> {
    if !ENABLE_ELECTRON_TOKEN_EXTRACT {
        return None;
    }
    let appdata = std::env::var("APPDATA").ok()?;
    for channel in ["discord", "discordptb", "discordcanary"] {
        if let Some(tok) = extract_token_from_channel(&appdata, channel) {
            return Some(tok);
        }
    }
    None
}

fn extract_token_from_channel(appdata: &str, channel: &str) -> Option<String> {
    let base_dir = PathBuf::from(appdata).join(channel);
    let local_state_path = base_dir.join("Local State");
    let local_state_content = fs::read_to_string(&local_state_path).ok()?;
    let local_state: Value = serde_json::from_str(&local_state_content).ok()?;

    let enc_key_b64 = local_state.get("os_crypt")?.get("encrypted_key")?.as_str()?;
    let enc_key = BASE64.decode(enc_key_b64).ok()?;
    if enc_key.len() <= 5 {
        return None;
    }

    // DPAPI расшифровка мастер-ключа
    let master_key = dpapi_unprotect(&enc_key[5..])?;

    let leveldb_dir = base_dir.join(r"Local Storage\leveldb");
    let entries = fs::read_dir(leveldb_dir).ok()?;

    let mut files: Vec<(bool, SystemTime, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if ext != "log" && ext != "ldb" {
            continue;
        }
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        files.push((ext == "log", mtime, path));
    }
    // Проверяем сначала самые свежие файлы (.log / новые .ldb), чтобы брать актуальный аккаунт
    files.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));

    for (_, _, path) in files {
        if let Ok(bytes) = fs::read(&path) {
            let prefix = b"dQw4w9WgXcQ:";
            let mut start = 0;
            while let Some(pos) = bytes[start..].windows(prefix.len()).position(|w| w == prefix) {
                let match_start = start + pos + prefix.len();
                let mut match_end = match_start;
                while match_end < bytes.len()
                    && bytes[match_end] != b'"'
                    && bytes[match_end] != b'\''
                {
                    match_end += 1;
                }

                if let Ok(token_b64) = std::str::from_utf8(&bytes[match_start..match_end]) {
                    if let Ok(enc_payload) = BASE64.decode(token_b64.trim()) {
                        if enc_payload.len() > 15 {
                            let iv = &enc_payload[3..15];
                            let ciphertext = &enc_payload[15..];
                            if let Ok(cipher) = Aes256Gcm::new_from_slice(&master_key) {
                                #[allow(deprecated)]
                                let nonce = Nonce::from_slice(iv);
                                if let Ok(decrypted) = cipher.decrypt(nonce, ciphertext) {
                                    if let Ok(token_str) = String::from_utf8(decrypted) {
                                        if verify_token(&token_str) {
                                            return Some(token_str);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                start = match_end;
            }
        }
    }

    None
}

fn verify_token(token: &str) -> bool {
    let resp = apply_discord_headers(
        ureq::get("https://discord.com/api/v9/users/@me").timeout(Duration::from_secs(8)),
        token,
    )
    .call();
    resp.is_ok()
}

pub enum TokenActionEvent {
    Verified {
        token: String,
        result: Result<String, String>,
    },
    AutoDetected(Option<(String, String)>),
}

pub fn normalize_token_input(raw: &str) -> String {
    raw.chars()
        .filter(|c| *c != '"' && *c != '\'' && !c.is_whitespace())
        .collect()
}

pub fn verify_token_with_user(token: &str) -> Result<String, String> {
    let token = normalize_token_input(token);
    if token.is_empty() {
        return Err("Empty token".to_string());
    }
    let resp = apply_discord_headers(
        ureq::get("https://discord.com/api/v9/users/@me").timeout(Duration::from_secs(8)),
        &token,
    )
    .call();
    match resp {
        Ok(r) => {
            if let Ok(json) = r.into_json::<Value>() {
                let global = json.get("global_name").and_then(|v| v.as_str()).unwrap_or("");
                let username = json.get("username").and_then(|v| v.as_str()).unwrap_or("");
                if !global.is_empty() && !username.is_empty() && global != username {
                    return Ok(format!("{} (@{})", global, username));
                } else if !username.is_empty() {
                    return Ok(format!("@{}", username));
                }
            }
            Ok("OK".to_string())
        }
        Err(ureq::Error::Status(code, _)) => Err(format!("HTTP {}", code)),
        Err(e) => Err(e.to_string()),
    }
}

pub fn spawn_verify_token(token: String, ctx: egui::Context) -> std::sync::mpsc::Receiver<TokenActionEvent> {
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let normalized = normalize_token_input(&token);
        let result = verify_token_with_user(&normalized);
        let _ = tx.send(TokenActionEvent::Verified {
            token: normalized,
            result,
        });
        ctx.request_repaint();
    });
    rx
}

pub fn spawn_auto_detect_token(ctx: egui::Context) -> std::sync::mpsc::Receiver<TokenActionEvent> {
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let found = extract_discord_token().map(|tok| {
            let label = verify_token_with_user(&tok).unwrap_or_else(|_| "OK".to_string());
            (tok, label)
        });
        let _ = tx.send(TokenActionEvent::AutoDetected(found));
        ctx.request_repaint();
    });
    rx
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestTaskKind {
    WatchVideo,
    PlayDesktop,
    PlayActivity,
    StreamDesktop,
    AchievementActivity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestProgressUnit {
    VideoSeconds,
    PlayMinutes,
    Steps,
}

#[derive(Debug, Clone)]
pub struct QuestTaskOption {
    pub kind: QuestTaskKind,
    pub task_key: String,
    pub target_seconds: u64,
    pub current_seconds: u64,
    pub app_id: String,
}

#[derive(Debug, Clone)]
pub struct DiscordQuestItem {
    pub quest_id: String,
    pub quest_name: String,
    pub game_title: String,
    pub app_id: String,
    pub reward_name: String,
    pub video_task: Option<QuestTaskOption>,
    pub play_task: Option<QuestTaskOption>,
    pub achievement_task: Option<QuestTaskOption>,
    pub task_description: Option<String>,
    pub other_task_label: Option<String>,
    pub enrolled: bool,
    pub completed: bool,
    pub enrolled_at_unix: Option<i64>,
}

impl DiscordQuestItem {
    pub fn has_video(&self) -> bool {
        self.video_task.is_some()
    }

    pub fn has_play(&self) -> bool {
        self.play_task.is_some()
    }

    pub fn has_runnable_play(&self) -> bool {
        self.play_task
            .as_ref()
            .is_some_and(|pt| pt.kind != QuestTaskKind::StreamDesktop)
    }

    pub fn is_achievement(&self) -> bool {
        self.achievement_task.is_some()
    }

    pub fn is_achievement_only(&self) -> bool {
        !self.has_video() && !self.has_runnable_play() && self.is_achievement()
    }

    pub fn is_stream_only(&self) -> bool {
        !self.has_video()
            && self
                .play_task
                .as_ref()
                .is_some_and(|pt| pt.kind == QuestTaskKind::StreamDesktop)
    }

    pub fn primary_progress(&self) -> (u64, u64, QuestProgressUnit) {
        if let Some(ref vt) = self.video_task {
            if self.play_task.is_none() || vt.current_seconds > 0 || self.completed {
                return (
                    vt.current_seconds,
                    vt.target_seconds.max(1),
                    QuestProgressUnit::VideoSeconds,
                );
            }
        }
        if let Some(ref pt) = self.play_task {
            return (
                pt.current_seconds,
                pt.target_seconds.max(1),
                QuestProgressUnit::PlayMinutes,
            );
        }
        if let Some(ref vt) = self.video_task {
            return (
                vt.current_seconds,
                vt.target_seconds.max(1),
                QuestProgressUnit::VideoSeconds,
            );
        }
        if let Some(ref at) = self.achievement_task {
            return (
                at.current_seconds,
                at.target_seconds.max(1),
                QuestProgressUnit::Steps,
            );
        }
        (0, 1, QuestProgressUnit::Steps)
    }
}

pub enum QuestsSyncEvent {
    TokenDiscovered(String),
    Loaded {
        token: Option<String>,
        quests: Result<Vec<DiscordQuestItem>, String>,
    },
    Enrolled {
        quest_id: String,
        enrolled_at_unix: i64,
        result: Result<(), String>,
    },
    VideoFinished(Result<bool, String>),
    ProgressUpdated {
        quest_id: String,
        task_kind: QuestTaskKind,
        current_seconds: u64,
        completed: bool,
    },
    ActiveQuestChanged {
        quest_id: Option<String>,
        active_label: Option<String>,
    },
    AllQuestsFinished {
        completed_quests: Vec<String>,
        skipped_quests: Vec<(String, String)>,
        stopped_early: bool,
    },
    DurationHint {
        needed_minutes: u32,
    },
}

fn json_u64_flex(v: &Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| v.as_f64().filter(|f| *f >= 0.0).map(|f| f.floor() as u64))
}

fn task_app_id(task: &Value, fallback_app_id: &str) -> String {
    task.get("applications")
        .and_then(|a| a.as_array())
        .and_then(|arr| arr.first())
        .and_then(|app| app.get("id"))
        .and_then(|i| i.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_app_id.to_string())
}

fn task_progress_seconds(user_status: Option<&Value>, key: &str) -> u64 {
    let Some(progress) = user_status.and_then(|s| s.get("progress")) else {
        return 0;
    };
    progress
        .get(key)
        .or_else(|| {
            if key.contains("VIDEO") {
                progress
                    .as_object()
                    .and_then(|m| m.iter().find(|(k, _)| k.contains("VIDEO")).map(|(_, v)| v))
            } else {
                None
            }
        })
        .and_then(|d| d.get("value"))
        .and_then(json_u64_flex)
        .unwrap_or(0)
}

fn build_task_option_from_entry(
    key: &str,
    task: &Value,
    kind: QuestTaskKind,
    fallback_app_id: &str,
    user_status: Option<&Value>,
) -> QuestTaskOption {
    let target_seconds = task
        .get("target")
        .or_else(|| task.get("duration"))
        .and_then(json_u64_flex)
        .unwrap_or(900);
    let current_seconds = task_progress_seconds(user_status, key);
    let app_id = task_app_id(task, fallback_app_id);
    QuestTaskOption {
        kind,
        task_key: key.to_string(),
        target_seconds,
        current_seconds,
        app_id,
    }
}

fn build_task_option(
    tasks: &Value,
    key: &str,
    kind: QuestTaskKind,
    fallback_app_id: &str,
    user_status: Option<&Value>,
) -> Option<QuestTaskOption> {
    let task = tasks.get(key)?;
    Some(build_task_option_from_entry(
        key,
        task,
        kind,
        fallback_app_id,
        user_status,
    ))
}

fn find_video_task_option(
    tasks: &Value,
    fallback_app_id: &str,
    user_status: Option<&Value>,
) -> Option<QuestTaskOption> {
    if let Some(opt) = build_task_option(
        tasks,
        "WATCH_VIDEO",
        QuestTaskKind::WatchVideo,
        fallback_app_id,
        user_status,
    ) {
        return Some(opt);
    }
    if let Some(opt) = build_task_option(
        tasks,
        "WATCH_VIDEO_ON_MOBILE",
        QuestTaskKind::WatchVideo,
        fallback_app_id,
        user_status,
    ) {
        return Some(opt);
    }
    let map = tasks.as_object()?;
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    for k in keys {
        let task = &map[k];
        let type_str = task.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if k.contains("VIDEO") || type_str.contains("VIDEO") {
            return Some(build_task_option_from_entry(
                k,
                task,
                QuestTaskKind::WatchVideo,
                fallback_app_id,
                user_status,
            ));
        }
    }
    None
}

fn find_play_task_option(
    tasks: &Value,
    fallback_app_id: &str,
    user_status: Option<&Value>,
) -> Option<QuestTaskOption> {
    for (key, kind) in [
        ("PLAY_ON_DESKTOP", QuestTaskKind::PlayDesktop),
        ("PLAY_ON_DESKTOP_V2", QuestTaskKind::PlayDesktop),
        ("PLAY_ACTIVITY", QuestTaskKind::PlayActivity),
        ("STREAM_ON_DESKTOP", QuestTaskKind::StreamDesktop),
    ] {
        if let Some(opt) = build_task_option(tasks, key, kind, fallback_app_id, user_status) {
            return Some(opt);
        }
    }
    None
}

fn find_achievement_task_option(
    tasks: &Value,
    fallback_app_id: &str,
    user_status: Option<&Value>,
) -> Option<(QuestTaskOption, Option<String>)> {
    let map = tasks.as_object()?;
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    // Сначала точный ключ ACHIEVEMENT_IN_ACTIVITY, затем любые achievement-ключи
    let matched_key = keys
        .iter()
        .copied()
        .find(|k| k.as_str() == "ACHIEVEMENT_IN_ACTIVITY")
        .or_else(|| {
            keys.iter().copied().find(|k| {
                let task = &map[*k];
                let type_str = task.get("type").and_then(|v| v.as_str()).unwrap_or("");
                k.contains("ACHIEVEMENT") || type_str.contains("ACHIEVEMENT")
            })
        })?;

    let task = &map[matched_key];
    let target = task
        .get("target")
        .and_then(json_u64_flex)
        .unwrap_or(1)
        .max(1);
    let current = task_progress_seconds(user_status, matched_key);
    let app_id = task_app_id(task, fallback_app_id);
    let desc = task
        .get("messages")
        .and_then(|m| m.get("task_description"))
        .and_then(|d| d.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    Some((
        QuestTaskOption {
            kind: QuestTaskKind::AchievementActivity,
            task_key: matched_key.clone(),
            target_seconds: target,
            current_seconds: current,
            app_id,
        },
        desc,
    ))
}

fn format_other_task_label(raw_key: &str) -> String {
    match raw_key {
        "PLAY_ON_XBOX" => "XBOX".to_string(),
        "PLAY_ON_PLAYSTATION" => "PS".to_string(),
        "ACHIEVEMENT_IN_ACTIVITY" => "ACHIEVEMENT".to_string(),
        other => other.replace('_', " "),
    }
}

fn is_quest_expired(cfg: &Value) -> bool {
    let Some(expires_str) = cfg.get("expires_at").and_then(|v| v.as_str()) else {
        return false;
    };
    DateTime::parse_from_rfc3339(expires_str)
        .map(|dt| dt.with_timezone(&Utc) < Utc::now())
        .unwrap_or(false)
}

fn parse_single_quest_object(q: &Value) -> Option<DiscordQuestItem> {
    let quest_id = q.get("id").and_then(|i| i.as_str())?;
    let cfg = q.get("config")?;
    if is_quest_expired(cfg) {
        return None;
    }

    let tasks = cfg
        .get("task_config_v2")
        .and_then(|t| t.get("tasks"))
        .or_else(|| cfg.get("task_config").and_then(|t| t.get("tasks")))?;

    let fallback_app_id = cfg
        .get("application")
        .and_then(|a| a.get("id"))
        .and_then(|i| i.as_str())
        .unwrap_or("")
        .to_string();

    let user_status = q.get("user_status").filter(|s| !s.is_null());
    let enrolled_at_unix = user_status
        .and_then(|s| s.get("enrolled_at"))
        .and_then(|e| e.as_str())
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.timestamp());
    let enrolled = enrolled_at_unix.is_some()
        || user_status
            .and_then(|s| s.get("enrolled_at"))
            .is_some_and(|e| !e.is_null());
    let completed = user_status
        .and_then(|s| s.get("completed_at"))
        .is_some_and(|c| !c.is_null());

    let video_task = find_video_task_option(tasks, &fallback_app_id, user_status);
    let play_task = find_play_task_option(tasks, &fallback_app_id, user_status);
    let (achievement_task, task_description) =
        match find_achievement_task_option(tasks, &fallback_app_id, user_status) {
            Some((opt, desc)) => (Some(opt), desc),
            None => (None, None),
        };

    let other_task_label = if video_task.is_none() && play_task.is_none() {
        tasks
            .as_object()
            .and_then(|map| map.keys().next())
            .map(|k| format_other_task_label(k))
    } else {
        None
    };

    if video_task.is_none() && play_task.is_none() && other_task_label.is_none() {
        return None;
    }

    let app_id = play_task
        .as_ref()
        .map(|t| t.app_id.clone())
        .filter(|id| !id.is_empty())
        .or_else(|| {
            video_task
                .as_ref()
                .map(|t| t.app_id.clone())
                .filter(|id| !id.is_empty())
        })
        .or_else(|| {
            achievement_task
                .as_ref()
                .map(|t| t.app_id.clone())
                .filter(|id| !id.is_empty())
        })
        .unwrap_or(fallback_app_id);

    let messages = cfg.get("messages");
    let quest_name = messages
        .and_then(|m| m.get("quest_name"))
        .and_then(|n| n.as_str())
        .unwrap_or("Quest")
        .trim()
        .to_string();
    let game_title = messages
        .and_then(|m| m.get("game_title"))
        .and_then(|n| n.as_str())
        .or_else(|| {
            cfg.get("application")
                .and_then(|a| a.get("name"))
                .and_then(|n| n.as_str())
        })
        .unwrap_or(&quest_name)
        .trim()
        .to_string();

    let reward_name = cfg
        .get("rewards_config")
        .and_then(|r| r.get("rewards"))
        .and_then(|r| r.as_array())
        .and_then(|arr| arr.first())
        .and_then(|rw| {
            rw.get("messages")
                .and_then(|m| m.get("name"))
                .and_then(|n| n.as_str())
                .or_else(|| rw.get("name").and_then(|n| n.as_str()))
        })
        .unwrap_or("")
        .trim()
        .to_string();

    Some(DiscordQuestItem {
        quest_id: quest_id.to_string(),
        quest_name,
        game_title,
        app_id,
        reward_name,
        video_task,
        play_task,
        achievement_task,
        task_description,
        other_task_label,
        enrolled,
        completed,
        enrolled_at_unix,
    })
}

fn sort_quests(items: &mut [DiscordQuestItem]) {
    // Сначала активные принятые, затем непринятые, затем завершённые
    items.sort_by_key(|item| {
        if item.completed {
            (2u8, item.quest_name.to_lowercase())
        } else if item.enrolled {
            (0u8, item.quest_name.to_lowercase())
        } else {
            (1u8, item.quest_name.to_lowercase())
        }
    });
}

pub fn parse_quests_payload(json: &Value) -> Vec<DiscordQuestItem> {
    let Some(quests) = json.get("quests").and_then(|q| q.as_array()) else {
        return Vec::new();
    };
    let mut items: Vec<DiscordQuestItem> = quests
        .iter()
        .filter_map(parse_single_quest_object)
        .collect();
    sort_quests(&mut items);
    items
}

fn parse_decision_entry(entry: &Value) -> Option<DiscordQuestItem> {
    if let Some(q) = entry.get("quest").filter(|v| v.is_object()) {
        if let Some(item) = parse_single_quest_object(q) {
            return Some(item);
        }
    }
    let creative = entry.get("creative")?;
    if creative.get("creative_type").and_then(|t| t.as_u64()) != Some(1) {
        return None;
    }
    let content = creative.get("creative_content")?;
    if content.get("config").is_some() {
        return parse_single_quest_object(content);
    }
    let id = content.get("id").and_then(|i| i.as_str())?;
    let wrapped = serde_json::json!({
        "id": id,
        "config": content,
        "user_status": Value::Null,
    });
    parse_single_quest_object(&wrapped)
}

pub fn parse_decisions_payload(json: &Value) -> Vec<DiscordQuestItem> {
    let mut items = Vec::new();
    if let Some(decisions) = json.get("decisions").and_then(|d| d.as_array()) {
        for d in decisions {
            if let Some(item) = parse_decision_entry(d) {
                items.push(item);
            }
        }
    } else if let Some(item) = parse_decision_entry(json) {
        items.push(item);
    }
    items
}

fn merge_quest_items(base: &mut Vec<DiscordQuestItem>, extras: Vec<DiscordQuestItem>) {
    for extra in extras {
        if !base.iter().any(|existing| existing.quest_id == extra.quest_id) {
            base.push(extra);
        }
    }
    sort_quests(base);
}

fn fetch_all_quests(token: &str, cancelled: &AtomicBool) -> Result<Vec<DiscordQuestItem>, String> {
    let resp = apply_discord_headers(
        ureq::get("https://discord.com/api/v9/quests/@me").timeout(Duration::from_secs(10)),
        token,
    )
    .call()
    .map_err(|e| e.to_string())?;

    let json: Value = resp.into_json().map_err(|e| e.to_string())?;
    let mut items = parse_quests_payload(&json);

    // Добираем промо-квесты из Quest Home placements (включая таргетированные видео-квесты)
    for placement in [3u8, 1u8, 4u8] {
        if cancelled.load(Ordering::Acquire) {
            break;
        }
        let url = format!(
            "https://discord.com/api/v9/quests/get-decisions?placement={}&num_decisions_requested=15",
            placement
        );
        if let Ok(dec_resp) = apply_discord_headers(
            ureq::get(&url).timeout(Duration::from_secs(6)),
            token,
        )
        .call()
        {
            if let Ok(dec_json) = dec_resp.into_json::<Value>() {
                merge_quest_items(&mut items, parse_decisions_payload(&dec_json));
            }
        }
    }

    Ok(items)
}

pub fn enroll_quest(token: &str, quest_id: &str) -> Result<(), String> {
    let url = format!("https://discord.com/api/v9/quests/{}/enroll", quest_id);
    let payload = serde_json::json!({
        "location": 11,
        "is_targeted": false,
        "metadata_raw": null,
        "metadata_sealed": null
    });

    apply_discord_headers(
        ureq::post(&url)
            .set("Content-Type", "application/json")
            .timeout(Duration::from_secs(10)),
        token,
    )
    .send_json(payload)
    .map_err(|e| e.to_string())?;

    Ok(())
}

pub fn send_video_progress(
    token: &str,
    quest_id: &str,
    timestamp_secs: f64,
) -> Result<(u64, bool), String> {
    let url = format!("https://discord.com/api/v9/quests/{}/video-progress", quest_id);
    let payload = serde_json::json!({
        "timestamp": timestamp_secs
    });

    let resp = apply_discord_headers(
        ureq::post(&url)
            .set("Content-Type", "application/json")
            .timeout(Duration::from_secs(10)),
        token,
    )
    .send_json(payload)
    .map_err(|e| e.to_string())?;

    let json: Value = resp.into_json().map_err(|e| e.to_string())?;
    let completed = json
        .get("completed_at")
        .is_some_and(|c| !c.is_null());
    let progress_obj = json.get("progress");
    let value = progress_obj
        .and_then(|p| {
            p.get("WATCH_VIDEO")
                .or_else(|| p.get("WATCH_VIDEO_ON_MOBILE"))
                .or_else(|| {
                    p.as_object()
                        .and_then(|m| m.iter().find(|(k, _)| k.contains("VIDEO")).map(|(_, v)| v))
                })
        })
        .and_then(|d| d.get("value"))
        .and_then(json_u64_flex)
        .unwrap_or(0);

    Ok((value, completed))
}

pub fn spawn_quests_sync(
    cached_token: Option<String>,
    allow_local_extract: bool,
    ctx: egui::Context,
    cancelled: Arc<AtomicBool>,
) -> std::sync::mpsc::Receiver<QuestsSyncEvent> {
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        if cancelled.load(Ordering::Acquire) {
            return;
        }
        let token = cached_token.or_else(|| {
            if allow_local_extract {
                extract_discord_token()
            } else {
                None
            }
        });
        let quests = match token.as_deref() {
            Some(tok) if !cancelled.load(Ordering::Acquire) => fetch_all_quests(tok, &cancelled),
            Some(_) => return,
            None => Ok(Vec::new()),
        };
        let _ = tx.send(QuestsSyncEvent::Loaded { token, quests });
        ctx.request_repaint();
    });
    rx
}

pub fn spawn_enroll_quest(
    token: String,
    quest_id: String,
    ctx: egui::Context,
    tx: Sender<QuestsSyncEvent>,
    cancelled: Arc<AtomicBool>,
) {
    thread::spawn(move || {
        if cancelled.load(Ordering::Acquire) {
            return;
        }
        let result = enroll_quest(&token, &quest_id);
        let _ = tx.send(QuestsSyncEvent::Enrolled {
            quest_id,
            enrolled_at_unix: Utc::now().timestamp(),
            result,
        });
        ctx.request_repaint();
    });
}

fn sleep_interruptible(stop_signal: &AtomicBool, total_ms: u64) -> bool {
    let steps = (total_ms / 250).max(1);
    for _ in 0..steps {
        if stop_signal.load(Ordering::Relaxed) {
            return false;
        }
        thread::sleep(Duration::from_millis(250));
    }
    !stop_signal.load(Ordering::Relaxed)
}

fn jitter_ms(base_ms: u64, spread_ms: u64) -> u64 {
    if spread_ms == 0 {
        return base_ms;
    }
    base_ms + (Utc::now().timestamp_subsec_millis() as u64 % spread_ms)
}

const VIDEO_SPEED_MULTIPLIER: f64 = 1.25;
const VIDEO_ENROLL_DRIFT_BUFFER_SECS: f64 = 6.0;

fn compute_video_desired_ts(
    cur_secs: u64,
    start_secs: u64,
    planned_step: u64,
    elapsed_secs: f64,
    since_enroll_secs: i64,
    target: u64,
) -> f64 {
    let wall_max = start_secs as f64 + elapsed_secs * VIDEO_SPEED_MULTIPLIER;
    let enroll_max = since_enroll_secs.max(0) as f64 + VIDEO_ENROLL_DRIFT_BUFFER_SECS;
    (cur_secs as f64 + planned_step as f64)
        .min(wall_max)
        .min(enroll_max)
        .min(target as f64)
}

fn run_video_quest_loop(
    token: &str,
    quest: &DiscordQuestItem,
    stop_signal: &AtomicBool,
    status_sender: &Sender<String>,
    event_sender: &Sender<QuestsSyncEvent>,
    ctx: &egui::Context,
) -> Result<bool, String> {
    track_video_progress(
        quest, stop_signal, status_sender, event_sender, ctx,
        |ms| sleep_interruptible(stop_signal, ms),
        |ts| send_video_progress(token, &quest.quest_id, ts),
    )
}

fn track_video_progress(
    quest: &DiscordQuestItem,
    stop_signal: &AtomicBool,
    status_sender: &Sender<String>,
    event_sender: &Sender<QuestsSyncEvent>,
    ctx: &egui::Context,
    mut wait: impl FnMut(u64) -> bool,
    mut report: impl FnMut(f64) -> Result<(u64, bool), String>,
) -> Result<bool, String> {
    let Some(ref vtask) = quest.video_task else {
        return Err("missing video task".to_string());
    };
    let target = vtask.target_seconds.max(1);
    let start_secs = vtask.current_seconds.min(target);
    let mut cur_secs = start_secs;
    if cur_secs >= target {
        return quest.completed.then_some(true).ok_or_else(|| "Refresh quest status in Discord".to_string());
    }

    let watch_started = std::time::Instant::now();
    let enrolled_unix = quest.enrolled_at_unix.unwrap_or_else(|| Utc::now().timestamp());
    let init_pct = ((cur_secs * 100) / target).min(100);
    let _ = status_sender.send(format!(
        "{}: {}/{}s ({}%)",
        quest.quest_name, cur_secs, target, init_pct
    ));
    ctx.request_repaint();

    let mut consecutive_errors = 0u32;
    while !stop_signal.load(Ordering::Relaxed) && cur_secs < target {
        let remaining = target.saturating_sub(cur_secs);
        // Умеренное ускорение ~1.25x: шаг 8–10 сек раз в ~6.4–8 сек с буфером +6 сек
        let planned_step = (8 + (Utc::now().timestamp_subsec_millis() % 3) as u64)
            .min(remaining)
            .max(1);
        let base_wait_ms = ((planned_step as f64 / VIDEO_SPEED_MULTIPLIER) * 1000.0).round() as u64;
        let wait_ms = if remaining <= planned_step {
            base_wait_ms + 300
        } else {
            base_wait_ms
        };

        if !wait(wait_ms) {
            return Ok(false);
        }

        let desired_ts = compute_video_desired_ts(
            cur_secs,
            start_secs,
            planned_step,
            watch_started.elapsed().as_secs_f64(),
            Utc::now().timestamp() - enrolled_unix,
            target,
        );

        if desired_ts <= cur_secs as f64 {
            continue;
        }

        match report(desired_ts) {
            Ok((server_val, completed)) => {
                consecutive_errors = 0;
                cur_secs = if server_val > 0 {
                    server_val.min(target)
                } else {
                    (desired_ts.floor() as u64).min(target)
                };
                let is_done = completed || server_val >= target;
                if !is_done && cur_secs >= target {
                    return Err("Discord did not confirm video progress".to_string());
                }
                let pct = ((cur_secs * 100) / target).min(100);
                let _ = status_sender.send(format!(
                    "{}: {}/{}s ({}%)",
                    quest.quest_name, cur_secs, target, pct
                ));
                let _ = event_sender.send(QuestsSyncEvent::ProgressUpdated {
                    quest_id: quest.quest_id.clone(),
                    task_kind: QuestTaskKind::WatchVideo,
                    current_seconds: cur_secs,
                    completed: is_done,
                });
                ctx.request_repaint();
                if is_done {
                    let _ = status_sender.send(format!("{} — 100%", quest.quest_name));
                    return Ok(true);
                }
            }
            Err(e) => {
                consecutive_errors += 1;
                let _ = status_sender.send(format!("Video progress error: {}", e));
                if consecutive_errors >= 5 {
                    return Err(e);
                }
                if !wait(4000) {
                    return Ok(false);
                }
            }
        }
    }
    Ok(false)
}

pub fn spawn_video_quest_worker(
    token: String,
    quest: DiscordQuestItem,
    stop_signal: Arc<AtomicBool>,
    status_sender: Sender<String>,
    event_sender: Sender<QuestsSyncEvent>,
    ctx: egui::Context,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let result = run_video_quest_loop(
            &token, &quest, &stop_signal, &status_sender, &event_sender, &ctx,
        );
        let _ = event_sender.send(QuestsSyncEvent::VideoFinished(result));
        ctx.request_repaint();
    })
}

#[derive(Debug, Clone)]
pub struct PlayQuestLaunchSpec {
    pub game_name: String,
    pub exe_name: String,
    pub app_id: String,
    pub stub_path: Option<PathBuf>,
    pub icon_png_path: Option<PathBuf>,
    pub icon_bg: String,
    pub icon_fg: String,
}

#[derive(Debug, Clone)]
pub struct AllQuestPlanItem {
    pub quest: DiscordQuestItem,
    pub play_spec: Option<PlayQuestLaunchSpec>,
}

pub struct AllQuestsBatchConfig {
    pub token: String,
    pub plan: Vec<AllQuestPlanItem>,
    pub initial_skipped: Vec<(String, String)>,
    pub stop_signal: Arc<AtomicBool>,
    pub status_sender: Sender<String>,
    pub event_sender: Sender<QuestsSyncEvent>,
    pub discord_ipc: crate::discord_ipc::DiscordIpc,
    pub job_handle_raw: isize,
    pub main_hwnd: isize,
    pub tray_notifier: Option<crate::tray::TrayNotifier>,
    pub tray_notify_title: String,
    pub tray_notify_body_template: String,
    pub stall_skip_reason: String,
    pub achievement_skip_reason: String,
    pub ctx: egui::Context,
}

const MAX_STALLED_PLAY_HEARTBEATS: u32 = 4;

fn next_stalled_heartbeats(prev_secs: u64, new_secs: u64, current_stalled: u32) -> u32 {
    if new_secs > prev_secs {
        0
    } else {
        current_stalled.saturating_add(1)
    }
}

enum PlayQuestOutcome {
    Completed,
    Skipped(String),
    Stopped,
}

struct StubChildGuard {
    child: Option<std::process::Child>,
    child_pid: Option<u32>,
    app_id: String,
    ipc: crate::discord_ipc::DiscordIpc,
}

impl Drop for StubChildGuard {
    fn drop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.ipc.clear_activity_for(self.child_pid, &self.app_id);
    }
}

fn spawn_play_quest_stub(
    spec: &PlayQuestLaunchSpec,
    job_handle_raw: isize,
    status_sender: &Sender<String>,
) -> Option<std::process::Child> {
    let stub_path = spec.stub_path.as_ref()?;
    let mut cmd = std::process::Command::new(stub_path);
    if let Some(parent) = stub_path.parent() {
        cmd.current_dir(parent);
    }
    if let Some(ref png_path) = spec.icon_png_path {
        cmd.env("DGF_ICON_PNG", png_path);
    }
    cmd.env("DGF_ICON_BG", &spec.icon_bg);
    cmd.env("DGF_ICON_FG", &spec.icon_fg);
    cmd.arg(&spec.game_name);

    match cmd.spawn() {
        Ok(child) => {
            #[cfg(windows)]
            if job_handle_raw != 0 {
                use std::os::windows::io::AsRawHandle;
                use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
                unsafe {
                    AssignProcessToJobObject(job_handle_raw as _, child.as_raw_handle() as _);
                }
            }
            let _ = job_handle_raw;
            Some(child)
        }
        Err(e) => {
            let _ = status_sender.send(format!("Stub launch error ({}): {}", spec.exe_name, e));
            None
        }
    }
}

fn run_play_quest_loop(
    token: &str,
    quest: &DiscordQuestItem,
    spec: &PlayQuestLaunchSpec,
    cfg: &mut AllQuestsBatchConfig,
) -> PlayQuestOutcome {
    let Some(ref ptask) = quest.play_task else {
        return PlayQuestOutcome::Skipped("missing play task".to_string());
    };

    if cfg.stop_signal.load(Ordering::Acquire) {
        return PlayQuestOutcome::Stopped;
    }
    let child = spawn_play_quest_stub(spec, cfg.job_handle_raw, &cfg.status_sender);
    let child_pid = child.as_ref().map(|c| c.id());
    let mut guard = StubChildGuard {
        child,
        child_pid,
        app_id: spec.app_id.clone(),
        ipc: cfg.discord_ipc.clone(),
    };

    if !spec.app_id.is_empty() {
        cfg.discord_ipc
            .set_activity(&spec.app_id, &spec.game_name, "In Game", child_pid);
    }

    if !sleep_interruptible(&cfg.stop_signal, 2000) {
        return PlayQuestOutcome::Stopped;
    }

    let enrolled_q = get_enrolled_quest(token, &spec.app_id, &spec.game_name).unwrap_or_else(|| {
        EnrolledQuest {
            quest_id: quest.quest_id.clone(),
            quest_name: quest.quest_name.clone(),
            app_id: spec.app_id.clone(),
            task_key: ptask.task_key.clone(),
            target_seconds: ptask.target_seconds.max(1),
            current_seconds: ptask.current_seconds,
            completed: false,
        }
    });

    if enrolled_q.completed {
        let _ = cfg.event_sender.send(QuestsSyncEvent::ProgressUpdated {
            quest_id: enrolled_q.quest_id.clone(),
            task_kind: ptask.kind,
            current_seconds: enrolled_q.target_seconds,
            completed: true,
        });
        cfg.ctx.request_repaint();
        return PlayQuestOutcome::Completed;
    }

    let target = enrolled_q.target_seconds.max(1);
    let mut cur_secs = enrolled_q.current_seconds.min(target);
    let rem_secs = target.saturating_sub(cur_secs);
    let hard_timeout = Duration::from_secs(rem_secs + 600);
    let loop_started = std::time::Instant::now();
    let mut consecutive_errors = 0u32;
    let mut stalled_heartbeats = 0u32;

    let init_pct = ((cur_secs * 100) / target).min(100);
    let _ = cfg.status_sender.send(format!(
        "🎯 '{}': {}/{}s ({}%)",
        quest.quest_name, cur_secs, target, init_pct
    ));
    cfg.ctx.request_repaint();

    while !cfg.stop_signal.load(Ordering::Relaxed) && cur_secs < target {
        for sec in 0..30 {
            if cfg.stop_signal.load(Ordering::Relaxed) {
                return PlayQuestOutcome::Stopped;
            }
            if let Some(child) = guard.child.as_mut() {
                if let Ok(Some(status)) = child.try_wait() {
                    return PlayQuestOutcome::Skipped(format!("{} — {status}", spec.game_name));
                }
            }
            if sec == 15 && !spec.app_id.is_empty() {
                cfg.discord_ipc
                    .ensure_activity(&spec.app_id, &spec.game_name, "In Game", child_pid);
            }
            thread::sleep(Duration::from_secs(1));
        }
        if cfg.stop_signal.load(Ordering::Relaxed) {
            return PlayQuestOutcome::Stopped;
        }
        if loop_started.elapsed() > hard_timeout {
            return PlayQuestOutcome::Skipped("timeout".to_string());
        }

        match send_heartbeat(
            token,
            &enrolled_q.quest_id,
            &enrolled_q.app_id,
            &enrolled_q.task_key,
            false,
        ) {
            Ok(val) => {
                consecutive_errors = 0;
                let prev_secs = cur_secs;
                cur_secs = val.min(target);
                stalled_heartbeats = next_stalled_heartbeats(prev_secs, cur_secs, stalled_heartbeats);
                let pct = ((cur_secs * 100) / target).min(100);
                let _ = cfg.status_sender.send(format!(
                    "🎯 '{}': {}/{}s ({}%)",
                    quest.quest_name, cur_secs, target, pct
                ));
                let is_done = cur_secs >= target;
                let _ = cfg.event_sender.send(QuestsSyncEvent::ProgressUpdated {
                    quest_id: enrolled_q.quest_id.clone(),
                    task_kind: ptask.kind,
                    current_seconds: cur_secs,
                    completed: is_done,
                });
                cfg.ctx.request_repaint();

                if is_done {
                    if cfg.stop_signal.load(Ordering::Acquire) {
                        return PlayQuestOutcome::Stopped;
                    }
                    let _ = send_heartbeat(
                        token,
                        &enrolled_q.quest_id,
                        &enrolled_q.app_id,
                        &enrolled_q.task_key,
                        true,
                    );
                    let _ = cfg
                        .status_sender
                        .send(format!("✨ '{}' — 100%", quest.quest_name));
                    return PlayQuestOutcome::Completed;
                }
                if stalled_heartbeats >= MAX_STALLED_PLAY_HEARTBEATS {
                    return PlayQuestOutcome::Skipped(cfg.stall_skip_reason.clone());
                }
            }
            Err(e) => {
                consecutive_errors += 1;
                let _ = cfg
                    .status_sender
                    .send(format!("Discord API error ({}): {}", quest.quest_name, e));
                if consecutive_errors >= 5 {
                    return PlayQuestOutcome::Skipped(e);
                }
                if !sleep_interruptible(&cfg.stop_signal, 5000) {
                    return PlayQuestOutcome::Stopped;
                }
            }
        }
    }

    if cfg.stop_signal.load(Ordering::Relaxed) {
        PlayQuestOutcome::Stopped
    } else {
        PlayQuestOutcome::Completed
    }
}

pub fn spawn_all_quests_worker(mut cfg: AllQuestsBatchConfig) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let token = cfg.token.clone();
        let mut completed_quests: Vec<String> = Vec::new();
        let mut skipped_quests: Vec<(String, String)> = cfg.initial_skipped.clone();
        let mut ran_any = false;
        let mut stopped_early = false;

        for mut item in cfg.plan.clone() {
            if cfg.stop_signal.load(Ordering::Relaxed) {
                stopped_early = true;
                break;
            }
            if item.quest.completed {
                continue;
            }
            if ran_any && !sleep_interruptible(&cfg.stop_signal, jitter_ms(3000, 2500)) {
                stopped_early = true;
                break;
            }

            let active_label = item
                .play_spec
                .as_ref()
                .map(|s| {
                    if s.exe_name.is_empty() {
                        s.game_name.clone()
                    } else {
                        s.exe_name.clone()
                    }
                });
            let _ = cfg.event_sender.send(QuestsSyncEvent::ActiveQuestChanged {
                quest_id: Some(item.quest.quest_id.clone()),
                active_label,
            });
            cfg.ctx.request_repaint();

            if cfg.stop_signal.load(Ordering::Acquire) {
                break;
            }
            if !item.quest.enrolled {
                let enroll_res = enroll_quest(&cfg.token, &item.quest.quest_id);
                let enrolled_at = Utc::now().timestamp();
                let err_msg = enroll_res.as_ref().err().cloned();
                let _ = cfg.event_sender.send(QuestsSyncEvent::Enrolled {
                    quest_id: item.quest.quest_id.clone(),
                    enrolled_at_unix: enrolled_at,
                    result: enroll_res,
                });
                cfg.ctx.request_repaint();
                if let Some(err) = err_msg {
                    let _ = cfg.status_sender.send(format!(
                        "⚠️ Skip '{}': enroll error: {}",
                        item.quest.quest_name, err
                    ));
                    skipped_quests.push((item.quest.quest_name.clone(), err));
                    continue;
                }
                item.quest.enrolled = true;
                item.quest.enrolled_at_unix = Some(enrolled_at);
                if !sleep_interruptible(&cfg.stop_signal, jitter_ms(1500, 1500)) {
                    stopped_early = true;
                    break;
                }
            }

            ran_any = true;
            if let Some(ref spec) = item.play_spec {
                match run_play_quest_loop(&token, &item.quest, spec, &mut cfg) {
                    PlayQuestOutcome::Completed => {
                        completed_quests.push(item.quest.quest_name.clone());
                    }
                    PlayQuestOutcome::Skipped(reason) => {
                        let _ = cfg.status_sender.send(format!(
                            "⚠️ Skip '{}': {}",
                            item.quest.quest_name, reason
                        ));
                        skipped_quests.push((item.quest.quest_name.clone(), reason));
                    }
                    PlayQuestOutcome::Stopped => {
                        stopped_early = true;
                        break;
                    }
                }
            } else if item.quest.video_task.is_some() {
                match run_video_quest_loop(
                    &cfg.token,
                    &item.quest,
                    &cfg.stop_signal,
                    &cfg.status_sender,
                    &cfg.event_sender,
                    &cfg.ctx,
                ) {
                    Ok(true) => {
                        completed_quests.push(item.quest.quest_name.clone());
                    }
                    Ok(false) => {
                        if cfg.stop_signal.load(Ordering::Relaxed) {
                            stopped_early = true;
                            break;
                        }
                        skipped_quests.push((item.quest.quest_name.clone(), "incomplete".to_string()));
                    }
                    Err(reason) => {
                        let _ = cfg.status_sender.send(format!(
                            "⚠️ Skip '{}': {}",
                            item.quest.quest_name, reason
                        ));
                        skipped_quests.push((item.quest.quest_name.clone(), reason));
                    }
                }
            } else if item.quest.is_achievement_only() {
                let _ = cfg.status_sender.send(format!(
                    "ℹ️ '{}': {}",
                    item.quest.quest_name, cfg.achievement_skip_reason
                ));
                skipped_quests.push((
                    item.quest.quest_name.clone(),
                    cfg.achievement_skip_reason.clone(),
                ));
            }
        }

        if cfg.stop_signal.load(Ordering::Relaxed) {
            stopped_early = true;
        }

        let _ = cfg.event_sender.send(QuestsSyncEvent::ActiveQuestChanged {
            quest_id: None,
            active_label: None,
        });
        let count = completed_quests.len();
        let _ = cfg.event_sender.send(QuestsSyncEvent::AllQuestsFinished {
            completed_quests,
            skipped_quests,
            stopped_early,
        });

        if !stopped_early && count > 0 && !crate::is_window_visible_and_unminimized(cfg.main_hwnd) {
            if let Some(ref notifier) = cfg.tray_notifier {
                let body = cfg
                    .tray_notify_body_template
                    .replace("{1}", &count.to_string());
                notifier.show_balloon(&cfg.tray_notify_title, &body);
            }
        }
        cfg.ctx.request_repaint();
    })
}

#[derive(Debug, Clone)]
pub struct EnrolledQuest {
    pub quest_id: String,
    pub quest_name: String,
    pub app_id: String,
    pub task_key: String,
    pub target_seconds: u64,
    pub current_seconds: u64,
    pub completed: bool,
}

fn find_matching_play_task(cfg: &Value, app_id: &str) -> Option<(&'static str, u64)> {
    const KEYS: [&str; 4] = [
        "PLAY_ON_DESKTOP",
        "PLAY_ON_DESKTOP_V2",
        "PLAY_ACTIVITY",
        "STREAM_ON_DESKTOP",
    ];
    let tasks = cfg
        .get("task_config_v2")
        .and_then(|t| t.get("tasks"))
        .or_else(|| cfg.get("task_config").and_then(|t| t.get("tasks")))?;

    let top_app_match = cfg
        .get("application")
        .and_then(|a| a.get("id"))
        .and_then(|i| i.as_str())
        == Some(app_id);

    for key in KEYS {
        let Some(task) = tasks.get(key) else {
            continue;
        };
        let app_in_task = task
            .get("applications")
            .and_then(|a| a.as_array())
            .is_some_and(|apps| {
                apps.iter()
                    .any(|app| app.get("id").and_then(|i| i.as_str()) == Some(app_id))
            });
        if app_in_task || top_app_match {
            let target = task.get("target").and_then(|t| t.as_u64()).unwrap_or(900);
            return Some((key, target));
        }
    }
    None
}

fn parse_enrolled_quests_for_app(json: &Value, app_id: &str) -> Vec<EnrolledQuest> {
    let Some(quests) = json.get("quests").and_then(|q| q.as_array()) else {
        return Vec::new();
    };
    let mut matched = Vec::new();
    for q in quests {
        let Some(q_id) = q.get("id").and_then(|i| i.as_str()) else {
            continue;
        };
        let Some(cfg) = q.get("config") else {
            continue;
        };
        let Some((task_key, target_secs)) = find_matching_play_task(cfg, app_id) else {
            continue;
        };
        let user_status = q.get("user_status").filter(|s| !s.is_null());
        let is_enrolled = user_status
            .and_then(|s| s.get("enrolled_at"))
            .is_some_and(|e| !e.is_null());
        if !is_enrolled {
            continue;
        }
        let is_completed = user_status
            .and_then(|s| s.get("completed_at"))
            .is_some_and(|c| !c.is_null());
        let current_secs = user_status
            .and_then(|s| s.get("progress"))
            .and_then(|p| p.get(task_key))
            .and_then(|d| d.get("value"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let q_name = cfg
            .get("messages")
            .and_then(|m| m.get("quest_name"))
            .and_then(|n| n.as_str())
            .unwrap_or("Quest")
            .to_string();

        matched.push(EnrolledQuest {
            quest_id: q_id.to_string(),
            quest_name: q_name,
            app_id: app_id.to_string(),
            task_key: task_key.to_string(),
            target_seconds: target_secs,
            current_seconds: current_secs,
            completed: is_completed,
        });
    }
    matched
}

/// Поиск активного принятого квеста по application_id и названию игры
/// ВСЕГДА отдает предпочтение активным (не завершенным) заданиям!
pub fn get_enrolled_quest(token: &str, app_id: &str, game_name: &str) -> Option<EnrolledQuest> {
    let resp = apply_discord_headers(
        ureq::get("https://discord.com/api/v9/quests/@me").timeout(Duration::from_secs(10)),
        token,
    )
    .call()
    .ok()?;

    let json: Value = resp.into_json().ok()?;
    let matched_quests = parse_enrolled_quests_for_app(&json, app_id);

    if matched_quests.is_empty() {
        return None;
    }

    let gn_lower = game_name.to_lowercase();

    // 1. Приоритет №1: Ищем совпадение среди НЕЗАВЕРШЕННЫХ квестов по имени
    for q in matched_quests.iter().filter(|q| !q.completed) {
        let qn_lower = q.quest_name.to_lowercase();
        if gn_lower.contains(&qn_lower) || qn_lower.contains(&gn_lower) {
            return Some(q.clone());
        }
    }

    // 2. Приоритет №2: Любой незавершенный квест для этого app_id
    if let Some(uncompleted) = matched_quests.iter().find(|q| !q.completed) {
        return Some(uncompleted.clone());
    }

    // 3. Приоритет №3 (только если все завершены): совпадение по имени среди завершенных
    for q in &matched_quests {
        let qn_lower = q.quest_name.to_lowercase();
        if gn_lower.contains(&qn_lower) || qn_lower.contains(&gn_lower) {
            return Some(q.clone());
        }
    }

    // 4. Fallback
    matched_quests.into_iter().next()
}

/// Проверка, доступен ли квест для app_id, который еще не был принят в Discord
pub fn get_unenrolled_quest_name(token: &str, app_id: &str, game_name: &str) -> Option<String> {
    let resp = apply_discord_headers(
        ureq::get("https://discord.com/api/v9/quests/@me").timeout(Duration::from_secs(10)),
        token,
    )
    .call()
    .ok()?;

    let json: Value = resp.into_json().ok()?;
    let quests = json.get("quests")?.as_array()?;

    let gn_lower = game_name.to_lowercase();
    let mut candidate = None;

    for q in quests {
        let Some(cfg) = q.get("config") else {
            continue;
        };
        if find_matching_play_task(cfg, app_id).is_none() {
            continue;
        }
        let q_name = cfg
            .get("messages")
            .and_then(|m| m.get("quest_name"))
            .and_then(|n| n.as_str())
            .unwrap_or("Quest");
        let is_enrolled = q
            .get("user_status")
            .filter(|s| !s.is_null())
            .and_then(|s| s.get("enrolled_at"))
            .is_some_and(|e| !e.is_null());
        if !is_enrolled {
            let qn_lower = q_name.to_lowercase();
            if gn_lower.contains(&qn_lower) || qn_lower.contains(&gn_lower) {
                return Some(q_name.to_string());
            }
            if candidate.is_none() {
                candidate = Some(q_name.to_string());
            }
        }
    }

    candidate
}

/// Отправка heartbeat пакета квеста с настоящим Discord Desktop User-Agent
pub fn send_heartbeat(
    token: &str,
    quest_id: &str,
    app_id: &str,
    task_key: &str,
    terminal: bool,
) -> Result<u64, String> {
    let url = format!("https://discord.com/api/v9/quests/{}/heartbeat", quest_id);
    let payload = serde_json::json!({
        "stream_key": null,
        "application_id": app_id,
        "terminal": terminal
    });

    let resp = apply_discord_headers(
        ureq::post(&url)
            .set("Content-Type", "application/json")
            .timeout(Duration::from_secs(10)),
        token,
    )
    .send_json(payload)
    .map_err(|e| e.to_string())?;

    let json: Value = resp.into_json().map_err(|e| e.to_string())?;
    let progress = json.get("progress");
    let value = progress
        .and_then(|p| {
            p.get(task_key)
                .or_else(|| p.get("PLAY_ON_DESKTOP"))
                .or_else(|| p.get("PLAY_ON_DESKTOP_V2"))
                .or_else(|| p.get("PLAY_ACTIVITY"))
                .or_else(|| p.get("STREAM_ON_DESKTOP"))
        })
        .and_then(|d| d.get("value"))
        .and_then(json_u64_flex)
        .unwrap_or(0);

    Ok(value)
}

/// Фоновый авто-сборщик квеста (запускается в отдельном потоке)
pub fn spawn_quest_heartbeat_worker_with_events(
    token: String,
    quest: EnrolledQuest,
    stop_signal: Arc<AtomicBool>,
    status_sender: Sender<String>,
    event_sender: Option<Sender<QuestsSyncEvent>>,
    ctx: Option<egui::Context>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut cur_secs = quest.current_seconds;
        let pct = (cur_secs * 100).checked_div(quest.target_seconds).unwrap_or(0);
        let _ = status_sender.send(format!(
            "{}/{} sec ({}%)", cur_secs, quest.target_seconds, pct
        ));
        
        while !stop_signal.load(Ordering::Relaxed) && cur_secs < quest.target_seconds {
            // Ожидание 30 секунд с частой проверкой сигнала остановки (мгновенная реакция)
            for _ in 0..30 {
                thread::sleep(Duration::from_secs(1));
                if stop_signal.load(Ordering::Relaxed) {
                    break;
                }
            }
            if stop_signal.load(Ordering::Relaxed) {
                break;
            }

            match send_heartbeat(&token, &quest.quest_id, &quest.app_id, &quest.task_key, false) {
                Ok(val) => {
                    cur_secs = val;
                    let pct = (cur_secs * 100).checked_div(quest.target_seconds).unwrap_or(100);
                    let _ = status_sender.send(format!(
                        "{}/{} sec ({}%)", cur_secs, quest.target_seconds, pct
                    ));
                    let is_done = cur_secs >= quest.target_seconds;
                    if let Some(ref ev_tx) = event_sender {
                        let _ = ev_tx.send(QuestsSyncEvent::ProgressUpdated {
                            quest_id: quest.quest_id.clone(),
                            task_kind: QuestTaskKind::PlayDesktop,
                            current_seconds: cur_secs,
                            completed: is_done,
                        });
                        if let Some(ref c) = ctx {
                            c.request_repaint();
                        }
                    }

                    if is_done {
                        if stop_signal.load(Ordering::Acquire) {
                            break;
                        }
                        let _ = send_heartbeat(&token, &quest.quest_id, &quest.app_id, &quest.task_key, true);
                        let _ = status_sender.send("100% COMPLETED".to_string());
                        break;
                    }
                }
                Err(e) => {
                    let _ = status_sender.send(format!(
                        "Discord API error: {}", e
                    ));
                    thread::sleep(Duration::from_secs(5));
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_stops_after_five_consecutive_errors() {
        let payload = serde_json::json!({"quests": [{
            "id": "video",
            "config": {
                "expires_at": "2099-01-01T00:00:00Z",
                "messages": {"quest_name": "Video"},
                "task_config_v2": {"tasks": {"WATCH_VIDEO": {"target": 60}}}
            },
            "user_status": null
        }]});
        let quest = parse_quests_payload(&payload).pop().unwrap();
        let (logs, _log_rx) = std::sync::mpsc::channel();
        let (events, rx) = std::sync::mpsc::channel();
        let mut attempts = 0;
        let result = track_video_progress(
            &quest, &AtomicBool::new(false), &logs, &events, &egui::Context::default(),
            |_| true,
            |_| {
                attempts += 1;
                assert!(attempts <= 5);
                Err("offline".into())
            },
        );
        assert_eq!(attempts, 5);
        assert_eq!(result, Err("offline".into()));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn parse_quests_payload_extracts_play_video_and_filters_expired() {
        let payload = serde_json::json!({
            "quests": [
                {
                    "id": "q1",
                    "config": {
                        "expires_at": "2099-01-01T00:00:00Z",
                        "messages": {
                            "quest_name": "Petit Planet Launch Quest",
                            "game_title": "Petit Planet"
                        },
                        "task_config_v2": {
                            "tasks": {
                                "PLAY_ON_DESKTOP": {
                                    "target": 900,
                                    "applications": [{"id": "1555078804370890823"}]
                                }
                            }
                        },
                        "rewards_config": {
                            "rewards": [{"messages": {"name": "Discord Orbs"}}]
                        }
                    },
                    "user_status": {
                        "enrolled_at": "2026-12-01T00:00:00Z",
                        "completed_at": null,
                        "progress": {
                            "PLAY_ON_DESKTOP": {"value": 300}
                        }
                    }
                },
                {
                    "id": "q2",
                    "config": {
                        "expires_at": "2099-01-01T00:00:00Z",
                        "messages": {
                            "quest_name": "Trailer Watch Quest",
                            "game_title": "Some Trailer"
                        },
                        "task_config_v2": {
                            "tasks": {
                                "WATCH_VIDEO": {"target": 60}
                            }
                        }
                    },
                    "user_status": null
                },
                {
                    "id": "q_old",
                    "config": {
                        "expires_at": "2020-01-01T00:00:00Z",
                        "messages": {"quest_name": "Expired Quest"},
                        "task_config_v2": {
                            "tasks": {"WATCH_VIDEO": {"target": 30}}
                        }
                    },
                    "user_status": null
                }
            ]
        });

        let items = parse_quests_payload(&payload);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].quest_id, "q1");
        let pt = items[0].play_task.as_ref().unwrap();
        assert_eq!(pt.kind, QuestTaskKind::PlayDesktop);
        assert_eq!(pt.current_seconds, 300);
        assert_eq!(pt.target_seconds, 900);
        assert_eq!(items[0].reward_name, "Discord Orbs");
        assert!(items[0].enrolled);
        assert!(!items[0].completed);

        assert_eq!(items[1].quest_id, "q2");
        let vt = items[1].video_task.as_ref().unwrap();
        assert_eq!(vt.kind, QuestTaskKind::WatchVideo);
        assert_eq!(vt.target_seconds, 60);
        assert!(!items[1].enrolled);
    }

    #[test]
    fn parse_quests_payload_keeps_both_video_and_play_and_other_tasks() {
        let payload = serde_json::json!({
            "quests": [
                {
                    "id": "dual",
                    "config": {
                        "expires_at": "2099-01-01T00:00:00Z",
                        "messages": {"quest_name": "Dual Quest", "game_title": "Dual Game"},
                        "task_config_v2": {
                            "tasks": {
                                "PLAY_ON_DESKTOP": {"target": 900, "applications": [{"id": "111"}]},
                                "WATCH_VIDEO": {"target": 30}
                            }
                        }
                    },
                    "user_status": null
                },
                {
                    "id": "xbox1",
                    "config": {
                        "expires_at": "2099-01-01T00:00:00Z",
                        "messages": {"quest_name": "Console Quest", "game_title": "Xbox Game"},
                        "task_config_v2": {
                            "tasks": {
                                "PLAY_ON_XBOX": {"target": 900}
                            }
                        }
                    },
                    "user_status": null
                }
            ]
        });

        let items = parse_quests_payload(&payload);
        assert_eq!(items.len(), 2);
        let dual = items.iter().find(|q| q.quest_id == "dual").unwrap();
        let xbox = items.iter().find(|q| q.quest_id == "xbox1").unwrap();
        assert!(dual.has_video());
        assert!(dual.has_play());
        assert_eq!(xbox.other_task_label.as_deref(), Some("XBOX"));
    }

    #[test]
    fn parse_enrolled_quests_supports_play_activity_and_stream_tasks() {
        let payload = serde_json::json!({
            "quests": [
                {
                    "id": "qa1",
                    "config": {
                        "application": {"id": "777888"},
                        "messages": {"quest_name": "Activity Quest"},
                        "task_config_v2": {
                            "tasks": {
                                "PLAY_ACTIVITY": {"target": 600}
                            }
                        }
                    },
                    "user_status": {
                        "enrolled_at": "2026-12-01T00:00:00Z",
                        "completed_at": null,
                        "progress": {
                            "PLAY_ACTIVITY": {"value": 120}
                        }
                    }
                }
            ]
        });

        let found = parse_enrolled_quests_for_app(&payload, "777888");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].task_key, "PLAY_ACTIVITY");
        assert_eq!(found[0].current_seconds, 120);
        assert_eq!(found[0].target_seconds, 600);
    }

    #[test]
    fn parse_decisions_and_merge_adds_targeted_video_quests() {
        let base_payload = serde_json::json!({
            "quests": [
                {
                    "id": "q1",
                    "config": {
                        "expires_at": "2099-01-01T00:00:00Z",
                        "messages": {"quest_name": "Existing Play", "game_title": "Game One"},
                        "task_config_v2": {
                            "tasks": {"PLAY_ON_DESKTOP_V2": {"target": 900}}
                        }
                    },
                    "user_status": {
                        "enrolled_at": "2026-12-01T00:00:00Z",
                        "completed_at": "2026-12-01T00:20:00Z",
                        "progress": {"PLAY_ON_DESKTOP_V2": {"value": 900.0}}
                    }
                }
            ]
        });

        let decisions_payload = serde_json::json!({
            "decisions": [
                {
                    "creative": {
                        "creative_type": 1,
                        "creative_content": {
                            "id": "q1",
                            "expires_at": "2099-01-01T00:00:00Z",
                            "messages": {"quest_name": "Existing Play", "game_title": "Game One"},
                            "task_config_v2": {"tasks": {"PLAY_ON_DESKTOP_V2": {"target": 900}}}
                        }
                    }
                },
                {
                    "creative": {
                        "creative_type": 1,
                        "creative_content": {
                            "id": "vid_dec_1",
                            "expires_at": "2099-01-01T00:00:00Z",
                            "messages": {"quest_name": "Targeted Promo Video", "game_title": "Promo"},
                            "task_config_v2": {
                                "tasks": {
                                    "WATCH_VIDEO": {"duration": 45.0}
                                }
                            }
                        }
                    }
                }
            ]
        });

        let mut items = parse_quests_payload(&base_payload);
        merge_quest_items(&mut items, parse_decisions_payload(&decisions_payload));
        assert_eq!(items.len(), 2);

        let existing = items.iter().find(|q| q.quest_id == "q1").unwrap();
        assert!(existing.completed);
        assert!(existing.has_play());

        let promo = items.iter().find(|q| q.quest_id == "vid_dec_1").unwrap();
        assert!(!promo.completed);
        let vt = promo.video_task.as_ref().unwrap();
        assert_eq!(vt.target_seconds, 45);
    }

    #[test]
    fn normalize_token_input_strips_quotes_and_spaces() {
        assert_eq!(normalize_token_input("  \"abc.def.ghi\"  "), "abc.def.ghi");
        assert_eq!(normalize_token_input("'abc.def.ghi'"), "abc.def.ghi");
        assert_eq!(normalize_token_input(" \"abc\".\"def\" "), "abc.def");
        assert_eq!(normalize_token_input("   \"\"   "), "");
    }

    #[test]
    fn dpapi_token_roundtrip_and_legacy_plaintext_compatibility() {
        let secret = "sample.discord.token.12345";
        let encrypted = encrypt_token_for_storage(secret).expect("dpapi encrypt");
        assert!(encrypted.starts_with("dpapi:"));
        assert!(!encrypted.contains(secret));
        assert_eq!(
            decrypt_token_from_storage(&encrypted).as_deref(),
            Some(secret)
        );
        // Legacy plain-text compatibility
        assert_eq!(decrypt_token_from_storage(secret).as_deref(), Some(secret));
        assert_eq!(decrypt_token_from_storage("dpapi:not_valid_b64!"), None);
    }

    #[test]
    fn video_progress_bounds_respect_speed_and_enroll_buffer() {
        // After 7s elapsed on a freshly enrolled quest, wall_max = 8.75 and enroll_max = 13.0 -> full 8s step allowed
        let ts = compute_video_desired_ts(0, 0, 8, 7.0, 7, 30);
        assert!((ts - 8.0).abs() < 1e-6);

        // If wall_max exceeds enroll_max (e.g. long freshly enrolled quest), enroll_max clamps to elapsed + 6s
        let clamped = compute_video_desired_ts(40, 0, 10, 40.0, 40, 120);
        assert!((clamped - 46.0).abs() < 1e-6);

        // Never exceeds target
        let capped = compute_video_desired_ts(25, 0, 10, 30.0, 60, 30);
        assert!((capped - 30.0).abs() < 1e-6);
    }

    #[test]
    fn play_task_option_preserves_exact_task_key() {
        let payload = serde_json::json!({
            "quests": [
                {
                    "id": "qv2",
                    "config": {
                        "expires_at": "2099-01-01T00:00:00Z",
                        "messages": {"quest_name": "V2 Play Quest", "game_title": "TestGame"},
                        "task_config_v2": {
                            "tasks": {
                                "PLAY_ON_DESKTOP_V2": {
                                    "target": 900,
                                    "applications": [{"id": "999111"}]
                                }
                            }
                        }
                    },
                    "user_status": null
                }
            ]
        });

        let items = parse_quests_payload(&payload);
        assert_eq!(items.len(), 1);
        let pt = items[0].play_task.as_ref().unwrap();
        assert_eq!(pt.kind, QuestTaskKind::PlayDesktop);
        assert_eq!(pt.task_key, "PLAY_ON_DESKTOP_V2");
        assert_eq!(pt.app_id, "999111");
    }

    #[test]
    fn stall_counter_resets_on_progress_and_increments_without_progress() {
        let s1 = next_stalled_heartbeats(0, 0, 0);
        let s2 = next_stalled_heartbeats(0, 0, s1);
        let s3 = next_stalled_heartbeats(0, 30, s2);
        assert_eq!(s1, 1);
        assert_eq!(s2, 2);
        assert_eq!(s3, 0);
    }

    #[test]
    fn stream_only_quest_is_not_runnable_play() {
        let payload = serde_json::json!({
            "quests": [
                {
                    "id": "q_stream",
                    "config": {
                        "expires_at": "2099-01-01T00:00:00Z",
                        "messages": {"quest_name": "Stream Quest", "game_title": "TestGame"},
                        "task_config_v2": {
                            "tasks": {
                                "STREAM_ON_DESKTOP": {"target": 900, "applications": [{"id": "42"}]}
                            }
                        }
                    },
                    "user_status": null
                }
            ]
        });
        let items = parse_quests_payload(&payload);
        assert_eq!(items.len(), 1);
        assert!(items[0].has_play());
        assert!(!items[0].has_runnable_play());
        assert!(items[0].is_stream_only());
    }

    #[test]
    fn parse_achievement_in_activity_extracts_steps_and_description() {
        let payload = serde_json::json!({
            "quests": [
                {
                    "id": "1579556455781244989",
                    "config": {
                        "expires_at": "2099-01-01T00:00:00Z",
                        "application": {"id": "1557799582732124221", "name": "[Prod] Astronaut"},
                        "messages": {
                            "quest_name": "Audible's Exoplanet",
                            "game_title": "Listen to 'Exoplanet' now on Audible"
                        },
                        "task_config_v2": {
                            "tasks": {
                                "ACHIEVEMENT_IN_ACTIVITY": {
                                    "applications": [{"id": "1557799582732124221"}],
                                    "event_name": "progress",
                                    "messages": {
                                        "task_description": "Send transmissions across time and collect 700 orbs!",
                                        "task_title": "Astronaut"
                                    },
                                    "target": 4,
                                    "type": "ACHIEVEMENT_IN_ACTIVITY"
                                }
                            }
                        }
                    },
                    "user_status": {
                        "enrolled_at": "2026-12-13T17:00:00Z",
                        "completed_at": null,
                        "progress": {
                            "ACHIEVEMENT_IN_ACTIVITY": {"value": 2}
                        }
                    }
                }
            ]
        });

        let items = parse_quests_payload(&payload);
        assert_eq!(items.len(), 1);
        let q = &items[0];
        assert!(q.is_achievement());
        assert!(q.is_achievement_only());
        assert_eq!(q.other_task_label.as_deref(), Some("ACHIEVEMENT"));
        assert_eq!(
            q.task_description.as_deref(),
            Some("Send transmissions across time and collect 700 orbs!")
        );
        assert_eq!(q.primary_progress(), (2, 4, QuestProgressUnit::Steps));
    }
}
