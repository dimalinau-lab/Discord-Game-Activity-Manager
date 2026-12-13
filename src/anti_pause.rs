use std::fs;
use std::path::{Path, PathBuf};

const PATCH_MARKER: &str = "__discordAntiPauseInjected";

const PATCH_CODE: &str = r#"const electron = require('electron');

const ANTI_PAUSE_SCRIPT = `
(() => {
    try {
        if (window.__discordAntiPauseInjected) return;
        window.__discordAntiPauseInjected = true;

        // 1. Постоянная видимость вкладки и наличие фокуса
        try {
            Object.defineProperty(document, 'hidden', {
                get: () => false,
                configurable: true
            });
            Object.defineProperty(document, 'visibilityState', {
                get: () => 'visible',
                configurable: true
            });
            document.hasFocus = () => true;
        } catch (_) {}

        // 2. Блокировка событий потери фокуса в DOM
        const originalAddEventListener = EventTarget.prototype.addEventListener;
        EventTarget.prototype.addEventListener = function(type, listener, options) {
            if ((this === window || this === document) && 
                (type === 'blur' || type === 'visibilitychange' || type === 'webkitvisibilitychange')) {
                return;
            }
            return originalAddEventListener.call(this, type, listener, options);
        };

        ['visibilitychange', 'webkitvisibilitychange', 'blur'].forEach(evt => {
            window.addEventListener(evt, e => e.stopImmediatePropagation(), true);
            document.addEventListener(evt, e => e.stopImmediatePropagation(), true);
        });

        // 3. Блокировка программного вызова pause() у видеоэлементов (React effects, stores)
        const origPause = HTMLVideoElement.prototype.pause;
        HTMLVideoElement.prototype.pause = function(...args) {
            const evt = window.event;
            const isUserAction = evt && (evt.type === 'click' || evt.type === 'keydown' || evt.type === 'pointerup');
            if (!isUserAction) {
                console.log('[DiscordGameFarmer] Авто-пауза видео заблокирована');
                return;
            }
            return origPause.apply(this, args);
        };

        // 4. Авто-возобновление воспроизведения, если видео всё же приостановлено в фоне
        document.addEventListener('pause', (e) => {
            if (e.target instanceof HTMLVideoElement && !e.target.ended) {
                const evt = window.event;
                const isUserAction = evt && (evt.type === 'click' || evt.type === 'keydown' || evt.type === 'pointerup');
                if (!isUserAction) {
                    setTimeout(() => {
                        if (e.target.paused && !e.target.ended) {
                            e.target.play().catch(() => {});
                        }
                    }, 50);
                }
            }
        }, true);

        console.log('[DiscordGameFarmer] Анти-пауза видео активна');
    } catch (e) {
        console.error('[DiscordGameFarmer] Ошибка инициализации анти-паузы:', e);
    }
})();
`;

function setupWindow(win) {
    if (!win || !win.webContents || win.__antiPauseConfigured) return;
    win.__antiPauseConfigured = true;

    // Отключаем фоновый троттлинг таймеров и видео в Electron
    try {
        if (typeof win.webContents.setBackgroundThrottling === 'function') {
            win.webContents.setBackgroundThrottling(false);
        }
        win.webContents.backgroundThrottling = false;
    } catch (_) {}

    // Перехватываем IPC-сообщения главного процесса:
    // Подменяем MAIN_WINDOW_BLUR и MAIN_WINDOW_HIDDEN на MAIN_WINDOW_FOCUS,
    // чтобы WindowStore и видеоплеер Discord всегда считали окно активным
    const origSend = win.webContents.send;
    win.webContents.send = function(channel, ...args) {
        if (typeof channel === 'string' && (channel.endsWith('MAIN_WINDOW_BLUR') || channel.endsWith('MAIN_WINDOW_HIDDEN'))) {
            const focusChannel = channel.replace(/MAIN_WINDOW_(BLUR|HIDDEN)/, 'MAIN_WINDOW_FOCUS');
            return origSend.call(this, focusChannel, ...args);
        }
        return origSend.call(this, channel, ...args);
    };

    const inject = () => {
        win.webContents.executeJavaScript(ANTI_PAUSE_SCRIPT).catch(() => {});
    };
    win.webContents.on('dom-ready', inject);
    win.webContents.on('did-finish-load', inject);
    inject();
}

if (electron && electron.app) {
    electron.app.on('browser-window-created', (event, win) => {
        setupWindow(win);
    });
    if (electron.BrowserWindow && typeof electron.BrowserWindow.getAllWindows === 'function') {
        electron.BrowserWindow.getAllWindows().forEach(setupWindow);
    }
}

module.exports = require('./core.asar');
"#;

pub const DISCORD_CHANNELS: [&str; 4] = [
    "Discord",
    "DiscordCanary",
    "DiscordPTB",
    "DiscordDevelopment",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscordClientRuntime {
    Electron,
    Phoenix,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DiscordClientStatus {
    pub running_kind: Option<DiscordClientRuntime>,
    pub running_exe_path: Option<PathBuf>,
    pub running_version: Option<String>,
    pub running_channel: Option<String>,
    pub has_electron: bool,
    pub has_phoenix: bool,
    pub phoenix_version: Option<String>,
    pub channel_name: Option<String>,
}

impl DiscordClientStatus {
    /// Анти-пауза через JS-инъекцию поддерживается только в классическом Electron-клиенте.
    pub fn anti_pause_supported(&self) -> bool {
        match self.running_kind {
            Some(DiscordClientRuntime::Phoenix) => false,
            Some(DiscordClientRuntime::Electron) => self.has_electron,
            None => self.has_electron,
        }
    }

    /// Человекочитаемое описание обнаруженного клиента Discord.
    pub fn format_summary(&self, not_found_label: &str) -> String {
        match (
            self.running_kind,
            self.has_electron,
            self.phoenix_version.as_deref(),
        ) {
            (Some(DiscordClientRuntime::Phoenix), _, _) => "Phoenix".to_string(),
            (Some(DiscordClientRuntime::Electron), _, Some(_)) => {
                "Старый Discord (установлен и Phoenix)".to_string()
            }
            (Some(DiscordClientRuntime::Electron), _, None) => "Старый Discord".to_string(),
            (None, true, Some(_)) => "Старый Discord + Phoenix".to_string(),
            (None, true, None) => "Старый Discord".to_string(),
            (None, false, Some(_)) => "Phoenix".to_string(),
            (None, false, None) => not_found_label.to_string(),
        }
    }
}

pub fn classify_discord_exe_path(path: &Path) -> Option<DiscordClientRuntime> {
    let lower = path.to_string_lossy().to_lowercase();
    if lower.contains("\\phoenix-") || lower.contains("/phoenix-") {
        return Some(DiscordClientRuntime::Phoenix);
    }
    if lower.contains("\\app-") || lower.contains("/app-") {
        return Some(DiscordClientRuntime::Electron);
    }
    if let Some(parent) = path.parent() {
        if parent.join("discord_media_core.dll").exists() && !parent.join("resources").exists() {
            return Some(DiscordClientRuntime::Phoenix);
        }
        if parent.join("resources").exists() || parent.join("chrome_100_percent.pak").exists() {
            return Some(DiscordClientRuntime::Electron);
        }
    }
    None
}

#[cfg(windows)]
fn detect_running_discord_process() -> Option<(DiscordClientRuntime, PathBuf)> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    const TARGET_EXES: [&str; 4] = [
        "discord.exe",
        "discordcanary.exe",
        "discordptb.exe",
        "discorddevelopment.exe",
    ];

    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }

        let mut fallback: Option<(DiscordClientRuntime, PathBuf)> = None;
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

        if Process32FirstW(snapshot, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe_name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();

                if TARGET_EXES.contains(&exe_name.as_str()) {
                    let proc_handle =
                        OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32ProcessID);
                    if proc_handle != 0 {
                        let mut buf = [0u16; 1024];
                        let mut size = buf.len() as u32;
                        if QueryFullProcessImageNameW(proc_handle, 0, buf.as_mut_ptr(), &mut size)
                            != 0
                            && size > 0
                        {
                            let path = PathBuf::from(String::from_utf16_lossy(
                                &buf[..size as usize],
                            ));
                            if let Some(kind) = classify_discord_exe_path(&path) {
                                CloseHandle(proc_handle);
                                if kind == DiscordClientRuntime::Phoenix {
                                    CloseHandle(snapshot);
                                    return Some((kind, path));
                                }
                                if fallback.is_none() {
                                    fallback = Some((kind, path));
                                }
                            }
                        }
                        CloseHandle(proc_handle);
                    }
                }

                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snapshot);
        fallback
    }
}

#[cfg(not(windows))]
fn detect_running_discord_process() -> Option<(DiscordClientRuntime, PathBuf)> {
    None
}

fn find_latest_phoenix_version(channel_dir: &Path) -> Option<(String, PathBuf)> {
    let mut versions: Vec<(String, PathBuf)> = Vec::new();
    let entries = fs::read_dir(channel_dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            if let Some(ver) = name.strip_prefix("phoenix-") {
                versions.push((ver.to_string(), path));
            }
        }
    }
    versions.sort_by(|a, b| a.0.cmp(&b.0));
    versions.pop()
}

fn extract_running_meta(exe_path: &Path) -> (Option<String>, Option<String>) {
    let mut version = None;
    let mut channel = None;

    if let Some(parent) = exe_path.parent() {
        if let Some(dir_name) = parent.file_name().and_then(|n| n.to_str()) {
            if let Some(v) = dir_name.strip_prefix("phoenix-").or_else(|| dir_name.strip_prefix("app-")) {
                version = Some(v.to_string());
            }
        }
        let packaging_path = parent.join("discord-packaging.json");
        if let Ok(raw) = fs::read_to_string(&packaging_path) {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(ch) = json.get("channel").and_then(|c| c.as_str()) {
                    channel = Some(ch.to_string());
                }
            }
        }
    }
    if channel.is_none() {
        let lower = exe_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_lowercase();
        channel = match lower.as_str() {
            "discorddevelopment.exe" => Some("development".to_string()),
            "discordcanary.exe" => Some("canary".to_string()),
            "discordptb.exe" => Some("ptb".to_string()),
            "discord.exe" => Some("stable".to_string()),
            _ => None,
        };
    }

    (version, channel)
}

pub fn detect_discord_client_status() -> DiscordClientStatus {
    let mut status = DiscordClientStatus::default();
    if let Some((kind, path)) = detect_running_discord_process() {
        let (ver, ch) = extract_running_meta(&path);
        status.running_kind = Some(kind);
        status.running_version = ver;
        status.running_channel = ch;
        status.running_exe_path = Some(path);
    }

    if let Ok(localappdata) = std::env::var("LOCALAPPDATA") {
        let base = PathBuf::from(localappdata);
        for channel in DISCORD_CHANNELS {
            let channel_dir = base.join(channel);
            if !channel_dir.exists() {
                continue;
            }
            if status.channel_name.is_none() {
                status.channel_name = Some(channel.to_string());
            }
            if !status.has_electron && find_core_index_in_channel(&channel_dir).is_some() {
                status.has_electron = true;
            }
            if !status.has_phoenix {
                if let Some((ver, _)) = find_latest_phoenix_version(&channel_dir) {
                    status.has_phoenix = true;
                    status.phoenix_version = Some(ver);
                }
            }
        }
    }

    status
}

fn find_core_index_in_channel(discord_dir: &Path) -> Option<PathBuf> {
    if !discord_dir.exists() {
        return None;
    }

    let mut app_dirs = Vec::new();
    if let Ok(entries) = fs::read_dir(discord_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if name.starts_with("app-") {
                        app_dirs.push(path);
                    }
                }
            }
        }
    }
    app_dirs.sort();
    let latest_app = app_dirs.pop()?;

    let modules_dir = latest_app.join("modules");
    if let Ok(entries) = fs::read_dir(&modules_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if name.starts_with("discord_desktop_core") {
                        let index_js = path.join("discord_desktop_core").join("index.js");
                        if index_js.exists() {
                            return Some(index_js);
                        }
                    }
                }
            }
        }
    }

    None
}

pub fn find_discord_core_index_js() -> Option<PathBuf> {
    let localappdata = std::env::var("LOCALAPPDATA").ok()?;
    let base = PathBuf::from(localappdata);
    for channel in DISCORD_CHANNELS {
        if let Some(index_js) = find_core_index_in_channel(&base.join(channel)) {
            return Some(index_js);
        }
    }
    None
}

pub fn is_anti_pause_installed() -> bool {
    if let Some(index_js) = find_discord_core_index_js() {
        if let Ok(content) = fs::read_to_string(index_js) {
            return content.contains(PATCH_MARKER);
        }
    }
    false
}

pub fn install_anti_pause() -> Result<(), String> {
    let index_js = find_discord_core_index_js().ok_or("Файл Discord index.js не найден")?;
    let bak_path = index_js.with_extension("js.bak");

    if !bak_path.exists() {
        if let Ok(content) = fs::read_to_string(&index_js) {
            let _ = fs::write(&bak_path, content);
        }
    }

    fs::write(&index_js, PATCH_CODE).map_err(|e| format!("Ошибка записи index.js: {}", e))?;
    Ok(())
}

pub fn uninstall_anti_pause() -> Result<(), String> {
    let index_js = find_discord_core_index_js().ok_or("Файл Discord index.js не найден")?;
    let bak_path = index_js.with_extension("js.bak");

    if bak_path.exists() {
        if let Ok(content) = fs::read_to_string(&bak_path) {
            fs::write(&index_js, content).map_err(|e| format!("Ошибка восстановления: {}", e))?;
            let _ = fs::remove_file(bak_path);
            return Ok(());
        }
    }

    fs::write(&index_js, "module.exports = require('./core.asar');\n")
        .map_err(|e| format!("Ошибка записи: {}", e))?;
    Ok(())
}

pub fn restart_discord() -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        let running_before = detect_running_discord_process();

        let targets = [
            "Discord.exe",
            "DiscordCanary.exe",
            "DiscordPTB.exe",
            "DiscordDevelopment.exe",
        ];
        for target in &targets {
            let _ = Command::new("taskkill")
                .args(["/F", "/IM", target, "/T"])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }

        std::thread::sleep(std::time::Duration::from_millis(600));

        // Если был запущен конкретный клиент (например, портативный Phoenix / DiscordDevelopment.exe),
        // пробуем перезапустить его напрямую либо через корневой лаунчер канала.
        if let Some((_, ref running_exe)) = running_before {
            let lower = running_exe.to_string_lossy().to_lowercase();
            let is_managed_subdir = lower.contains("\\app-") || lower.contains("\\phoenix-");
            if !is_managed_subdir && running_exe.exists() {
                Command::new(running_exe)
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .map_err(|e| format!("Не удалось запустить {}: {}", running_exe.display(), e))?;
                return Ok(());
            }
        }

        let local_app_data = std::env::var("LOCALAPPDATA").unwrap_or_default();
        let launchers = [
            ("Discord", "Discord.exe"),
            ("DiscordCanary", "DiscordCanary.exe"),
            ("DiscordPTB", "DiscordPTB.exe"),
            ("DiscordDevelopment", "DiscordDevelopment.exe"),
        ];

        // 1. Современный корневой лаунчер Discord.exe (корректно запускает как Electron app-*, так и Phoenix phoenix-*)
        for (folder, exe_name) in &launchers {
            let channel_dir = PathBuf::from(&local_app_data).join(folder);
            let root_launcher = channel_dir.join(exe_name);
            if root_launcher.exists() {
                Command::new(&root_launcher)
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .map_err(|e| format!("Не удалось запустить {}: {}", root_launcher.display(), e))?;
                return Ok(());
            }
        }

        // 2. Классический Squirrel Update.exe
        for (folder, exe_name) in &launchers {
            let update_exe = PathBuf::from(&local_app_data).join(folder).join("Update.exe");
            if update_exe.exists() {
                Command::new(&update_exe)
                    .args(["--processStart", exe_name])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .map_err(|e| format!("Не удалось запустить Discord через {}: {}", update_exe.display(), e))?;
                return Ok(());
            }
        }

        // 3. Прямой запуск из последней папки phoenix-* или app-*
        for (folder, exe_name) in &launchers {
            let channel_dir = PathBuf::from(&local_app_data).join(folder);
            if let Some((_, phoenix_dir)) = find_latest_phoenix_version(&channel_dir) {
                let direct_exe = phoenix_dir.join(exe_name);
                if direct_exe.exists() {
                    Command::new(&direct_exe)
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn()
                        .map_err(|e| format!("Не удалось запустить {}: {}", direct_exe.display(), e))?;
                    return Ok(());
                }
            }
        }

        if let Some(index_path) = find_discord_core_index_js() {
            let mut curr = index_path.as_path();
            while let Some(parent) = curr.parent() {
                if let Some(name) = parent.file_name().and_then(|n| n.to_str()) {
                    if name.starts_with("app-") {
                        for (_, exe_name) in &launchers {
                            let direct_exe = parent.join(exe_name);
                            if direct_exe.exists() {
                                Command::new(&direct_exe)
                                    .creation_flags(CREATE_NO_WINDOW)
                                    .spawn()
                                    .map_err(|e| format!("Не удалось запустить {}: {}", direct_exe.display(), e))?;
                                return Ok(());
                            }
                        }
                    }
                }
                curr = parent;
            }
        }

        Err("Исполняемый файл Discord не найден в LocalAppData".to_string())
    }

    #[cfg(not(windows))]
    {
        Err("Перезапуск Discord поддерживается только на Windows".to_string())
    }
}

/// Открывает `discord://` deep link напрямую в запущенном или установленном клиенте Discord, минуя браузер.
pub fn open_discord_deep_link(deep_link: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        if let Some((_, running_exe)) = detect_running_discord_process() {
            if running_exe.exists() {
                Command::new(&running_exe)
                    .args(["--url", "--", deep_link])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .map_err(|e| format!("Не удалось передать ссылку в {}: {}", running_exe.display(), e))?;
                return Ok(());
            }
        }

        let local_app_data = std::env::var("LOCALAPPDATA").unwrap_or_default();
        let launchers = [
            ("Discord", "Discord.exe"),
            ("DiscordCanary", "DiscordCanary.exe"),
            ("DiscordPTB", "DiscordPTB.exe"),
            ("DiscordDevelopment", "DiscordDevelopment.exe"),
        ];

        for (folder, exe_name) in &launchers {
            let root_launcher = PathBuf::from(&local_app_data).join(folder).join(exe_name);
            if root_launcher.exists() {
                Command::new(&root_launcher)
                    .args(["--url", "--", deep_link])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .map_err(|e| format!("Не удалось запустить {}: {}", root_launcher.display(), e))?;
                return Ok(());
            }
        }

        for (folder, exe_name) in &launchers {
            let channel_dir = PathBuf::from(&local_app_data).join(folder);
            if let Some((_, phoenix_dir)) = find_latest_phoenix_version(&channel_dir) {
                let direct_exe = phoenix_dir.join(exe_name);
                if direct_exe.exists() {
                    Command::new(&direct_exe)
                        .args(["--url", "--", deep_link])
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn()
                        .map_err(|e| format!("Не удалось запустить {}: {}", direct_exe.display(), e))?;
                    return Ok(());
                }
            }
        }

        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        let op: Vec<u16> = "open\0".encode_utf16().collect();
        let file: Vec<u16> = deep_link.encode_utf16().chain(std::iter::once(0)).collect();
        let rc = unsafe {
            ShellExecuteW(
                0,
                op.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        if rc > 32 {
            Ok(())
        } else {
            Err(format!("Не найден клиент Discord для открытия {}", deep_link))
        }
    }

    #[cfg(not(windows))]
    {
        let _ = deep_link;
        Err("Открытие ссылки Discord поддерживается только на Windows".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_phoenix_and_electron_paths() {
        assert_eq!(
            classify_discord_exe_path(Path::new(
                r"C:\Users\demo\AppData\Local\Discord\phoenix-2.0.101321\Discord.exe"
            )),
            Some(DiscordClientRuntime::Phoenix)
        );
        assert_eq!(
            classify_discord_exe_path(Path::new(
                r"C:\Users\demo\AppData\Local\Discord\app-1.0.9273\Discord.exe"
            )),
            Some(DiscordClientRuntime::Electron)
        );
    }

    #[test]
    fn anti_pause_support_matches_active_runtime() {
        let phoenix_active = DiscordClientStatus {
            running_kind: Some(DiscordClientRuntime::Phoenix),
            has_electron: true,
            has_phoenix: true,
            ..Default::default()
        };
        assert!(!phoenix_active.anti_pause_supported());

        let electron_active = DiscordClientStatus {
            running_kind: Some(DiscordClientRuntime::Electron),
            has_electron: true,
            has_phoenix: true,
            ..Default::default()
        };
        assert!(electron_active.anti_pause_supported());
    }
}


