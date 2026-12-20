#![windows_subsystem = "windows"]

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use chrono::Local;
use eframe::egui;
use serde::{Deserialize, Serialize};

// Вшитая база данных всех 25 887 игр Discord
const GAMES_DB_RAW: &str = include_str!("../games_db.json");

// Вшитый исполняемый файл процесса-заглушки (для автономной работы без зависимостей)
const EMBEDDED_DUMMY_GAME: &[u8] = include_bytes!("../target/release/dummy_game.exe");

#[cfg(windows)]
fn get_running_process_names() -> HashSet<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let mut names = HashSet::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot != INVALID_HANDLE_VALUE {
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snapshot, &mut entry) != 0 {
                loop {
                    let len = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let name = String::from_utf16_lossy(&entry.szExeFile[..len])
                        .to_lowercase()
                        .trim()
                        .to_string();
                    if !name.is_empty() {
                        names.insert(name);
                    }
                    if Process32NextW(snapshot, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snapshot);
        }
    }
    names
}

#[cfg(not(windows))]
fn get_running_process_names() -> HashSet<String> {
    HashSet::new()
}

#[derive(Clone, Debug)]
struct ActiveGame {
    name: String,
    exe_name: String,
    app_id: String,
}

#[derive(PartialEq, Clone, Copy, Debug)]
enum AppMode {
    Statistics,
    SingleGame,  // 1: Запустить 1 игру через поиск
    RandomBatch, // 2: Случайные игры (Рандом)
    Quests,      // 3: Квесты Discord
    Settings,    // 4: Настройки
}

#[derive(PartialEq, Eq, Clone, Copy, Debug, Serialize, Deserialize)]
enum GameViewMode {
    Grid,
    List,
}

#[derive(PartialEq, Eq, Clone, Copy, Debug, Serialize, Deserialize)]
enum GameSortMode {
    NameAsc,
    NameDesc,
    FavoritesFirst,
    DetectableExeFirst,
}

#[derive(PartialEq, Clone, Copy, Debug)]
enum QuestFilter {
    All,
    Available,
    Video,
    Play,
}

mod i18n;
use i18n::*;

mod discord_ipc;
use discord_ipc::DiscordIpc;

mod updater;
use updater::AutoUpdater;

mod quest_api;
mod anti_pause;
mod tray;
mod theme;
mod icon_cache;
mod db_sync;
use db_sync::DbGame;
mod parallax;
mod ui;
mod preferences;
mod dashboard;
use preferences::{Options, SettingsView, Alert};
mod session;
use session::{Kind as RunKind, Session, WorkerMessages};

const ICON_RGBA: &[u8] = include_bytes!("../app_icon_64.rgba");
const PHOENIX_GUIDE_SLIDES: [&[u8]; 4] = [
    include_bytes!("../assets/guide_step_1_devtools.png"),
    include_bytes!("../assets/guide_step_2_device_btn.png"),
    include_bytes!("../assets/guide_step_3_token_row.png"),
    include_bytes!("../assets/guide_step_4_copy_value.png"),
];

#[derive(PartialEq, Clone, Copy, Debug, Serialize, Deserialize)]
pub enum OperatingMode {
    ClassicElectron,
    PhoenixNoQuests,
    PhoenixAdvanced,
}

impl OperatingMode {
    pub fn quests_tab_visible(self) -> bool {
        !matches!(self, Self::PhoenixNoQuests)
    }

    pub fn allow_api(self) -> bool {
        !matches!(self, Self::PhoenixNoQuests)
    }

    pub fn allow_local_token_extract(self) -> bool {
        matches!(self, Self::ClassicElectron)
    }
}

#[derive(PartialEq, Clone, Debug, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    options: Options,
    #[serde(default)]
    remember_token: Option<bool>,
    #[serde(default = "default_language")]
    pub language: Language,
    #[serde(default = "default_ui_scale")]
    pub ui_scale: UiScale,
    #[serde(default = "default_interval_minutes")]
    pub interval_minutes: u32,
    #[serde(default = "default_batch_size")]
    pub batch_size: usize,
    #[serde(default = "default_true")]
    pub exclude_running_pc_games: bool,
    #[serde(default = "default_true")]
    pub minimize_to_tray: bool,
    #[serde(default)]
    pub farmed_history: Vec<String>,
    #[serde(default)]
    pub favorite_games: Vec<String>,
    #[serde(default)]
    pub random_only_favorites: bool,
    #[serde(default)]
    pub onboarding_completed: bool,
    #[serde(default = "default_true")]
    pub safe_no_api_mode: bool,
    #[serde(default)]
    pub operating_mode: Option<OperatingMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discord_token: Option<String>,
    #[serde(default = "default_true")]
    pub parallax_enabled: bool,
    #[serde(default)]
    pub parallax_theme: Option<parallax::ParallaxTheme>,
}

fn default_language() -> Language { Language::Ru }
fn default_ui_scale() -> UiScale { UiScale::Normal }
fn default_interval_minutes() -> u32 { 15 }
fn default_batch_size() -> usize { 8 }
fn default_true() -> bool { true }

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            options: Options::default(),
            remember_token: Some(false),
            language: default_language(),
            ui_scale: default_ui_scale(),
            interval_minutes: default_interval_minutes(),
            batch_size: default_batch_size(),
            exclude_running_pc_games: true,
            minimize_to_tray: true,
            farmed_history: Vec::new(),
            favorite_games: Vec::new(),
            random_only_favorites: false,
            onboarding_completed: false,
            safe_no_api_mode: true,
            operating_mode: Some(OperatingMode::PhoenixNoQuests),
            discord_token: None,
            parallax_enabled: true,
            parallax_theme: Some(parallax::ParallaxTheme::ObsidianPhoenix),
        }
    }
}

impl AppSettings {
    pub fn resolved_operating_mode(&self) -> OperatingMode {
        if let Some(mode) = self.operating_mode {
            mode
        } else if self.safe_no_api_mode {
            OperatingMode::PhoenixNoQuests
        } else {
            OperatingMode::ClassicElectron
        }
    }

    pub fn resolved_parallax_theme(&self) -> parallax::ParallaxTheme {
        if let Some(theme) = self.parallax_theme {
            theme
        } else if self.parallax_enabled {
            parallax::ParallaxTheme::ObsidianPhoenix
        } else {
            parallax::ParallaxTheme::Off
        }
    }
    fn file_path() -> PathBuf {
        if let Ok(curr_exe) = std::env::current_exe() {
            if let Some(parent) = curr_exe.parent() {
                return parent.join("settings.json");
            }
        }
        PathBuf::from("settings.json")
    }

    fn load_from(path: &Path) -> std::io::Result<Self> {
        match std::fs::read(path) {
            Ok(data) => serde_json::from_slice(&data).map_err(std::io::Error::other),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    fn save_to(&self, path: &Path) -> std::io::Result<()> {
        use std::io::Write;
        // Never discard an unreadable file, even on the first save after recovery.
        if let Ok(bytes) = std::fs::read(path) {
            if serde_json::from_slice::<Self>(&bytes).is_err() {
                let backup = path.with_extension(format!(
                    "corrupt-{}.json", Local::now().format("%Y%m%d-%H%M%S-%f")
                ));
                let mut out = std::fs::File::create_new(backup)?;
                out.write_all(&bytes)?;
                out.sync_all()?;
            }
        } else if path.try_exists()? {
            return Err(std::io::Error::other("Cannot read existing settings"));
        }
        let data = serde_json::to_vec_pretty(self)?;
        write_atomic(path, &data)
    }
}

fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = std::fs::File::create_new(&tmp)?;
    let result = (|| {
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}

const AUTOSTART_REG_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const AUTOSTART_VALUE_NAME: &str = "DiscordGameActivityManager";

fn format_autostart_command(exe_path: &Path) -> String {
    format!("\"{}\" --autostart", exe_path.display())
}

#[cfg(windows)]
fn run_hidden_reg(args: &[&str]) -> std::io::Result<std::process::Output> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    Command::new("reg.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
}

pub(crate) fn is_windows_autostart_enabled() -> bool {
    #[cfg(windows)]
    {
        run_hidden_reg(&["query", AUTOSTART_REG_KEY, "/v", AUTOSTART_VALUE_NAME])
            .is_ok_and(|o| o.status.success())
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub(crate) fn set_windows_autostart_enabled(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let cmd_val = format_autostart_command(&exe);
            let out = run_hidden_reg(&[
                "add",
                AUTOSTART_REG_KEY,
                "/v",
                AUTOSTART_VALUE_NAME,
                "/t",
                "REG_SZ",
                "/d",
                &cmd_val,
                "/f",
            ])
            .map_err(|e| e.to_string())?;
            if out.status.success() {
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
            }
        } else {
            let out = run_hidden_reg(&[
                "delete",
                AUTOSTART_REG_KEY,
                "/v",
                AUTOSTART_VALUE_NAME,
                "/f",
            ])
            .map_err(|e| e.to_string())?;
            if out.status.success() || !is_windows_autostart_enabled() {
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Err("Windows only".to_string())
    }
}

#[cfg(windows)]
pub(crate) fn is_window_visible_and_unminimized(main_hwnd: isize) -> bool {
    if main_hwnd == 0 {
        return false;
    }
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
    unsafe { IsWindowVisible(main_hwnd) != 0 && IsIconic(main_hwnd) == 0 }
}

#[cfg(not(windows))]
pub(crate) fn is_window_visible_and_unminimized(_main_hwnd: isize) -> bool {
    true
}

#[cfg(windows)]
pub(crate) fn wake_and_show_window(main_hwnd: isize, ctx: &eframe::egui::Context) {
    if main_hwnd != 0 {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            IsIconic, SetForegroundWindow, ShowWindowAsync, SW_RESTORE, SW_SHOW,
        };
        unsafe {
            let cmd = if IsIconic(main_hwnd) != 0 {
                SW_RESTORE
            } else {
                SW_SHOW
            };
            ShowWindowAsync(main_hwnd, cmd);
            SetForegroundWindow(main_hwnd);
        }
    }
    ctx.request_repaint();
}

#[cfg(not(windows))]
pub(crate) fn wake_and_show_window(_main_hwnd: isize, ctx: &eframe::egui::Context) {
    ctx.request_repaint();
}

#[cfg(windows)]
struct SingleInstanceGuard {
    mutex_handle: windows_sys::Win32::Foundation::HANDLE,
    show_event: windows_sys::Win32::Foundation::HANDLE,
    show_requested: Arc<AtomicBool>,
    stop_watcher: Arc<AtomicBool>,
    watcher_thread: Option<std::thread::JoinHandle<()>>,
}

#[cfg(windows)]
impl SingleInstanceGuard {
    fn acquire_or_signal_existing() -> Option<Self> {
        use std::ptr::null;
        use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
        use windows_sys::Win32::System::Threading::{
            CreateEventW, CreateMutexW, OpenEventW, SetEvent, EVENT_MODIFY_STATE,
        };

        let mutex_name: Vec<u16> = "Local\\DiscordGameFarmerSingleInstance\0".encode_utf16().collect();
        let event_name: Vec<u16> = "Local\\DiscordGameFarmerShowEvent\0".encode_utf16().collect();

        unsafe {
            let mutex = CreateMutexW(null(), 0, mutex_name.as_ptr());
            if mutex != 0 && GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(mutex);
                let ev = OpenEventW(EVENT_MODIFY_STATE, 0, event_name.as_ptr());
                if ev != 0 {
                    SetEvent(ev);
                    CloseHandle(ev);
                }
                return None;
            }
            let show_event = CreateEventW(null(), 0, 0, event_name.as_ptr());
            Some(Self {
                mutex_handle: mutex,
                show_event,
                show_requested: Arc::new(AtomicBool::new(false)),
                stop_watcher: Arc::new(AtomicBool::new(false)),
                watcher_thread: None,
            })
        }
    }

    fn start_watcher(&mut self, main_hwnd: isize, ctx: egui::Context) {
        if self.show_event == 0 || self.watcher_thread.is_some() {
            return;
        }
        let event_handle = self.show_event;
        let show_req = Arc::clone(&self.show_requested);
        let stop = Arc::clone(&self.stop_watcher);
        self.watcher_thread = std::thread::Builder::new()
            .name("single-instance-watcher".to_string())
            .spawn(move || {
                use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
                use windows_sys::Win32::System::Threading::{WaitForSingleObject, INFINITE};
                loop {
                    let wait = unsafe { WaitForSingleObject(event_handle, INFINITE) };
                    if stop.load(Ordering::Acquire) || wait != WAIT_OBJECT_0 {
                        break;
                    }
                    show_req.store(true, Ordering::Release);
                    wake_and_show_window(main_hwnd, &ctx);
                }
            })
            .ok();
    }

    fn poll_show_requested(&self) -> bool {
        if self.show_requested.swap(false, Ordering::AcqRel) {
            return true;
        }
        use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
        use windows_sys::Win32::System::Threading::WaitForSingleObject;

        if self.show_event == 0 {
            return false;
        }
        unsafe { WaitForSingleObject(self.show_event, 0) == WAIT_OBJECT_0 }
    }
}

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::SetEvent;
        self.stop_watcher.store(true, Ordering::Release);
        unsafe {
            if self.show_event != 0 {
                SetEvent(self.show_event);
            }
        }
        if let Some(handle) = self.watcher_thread.take() {
            let _ = handle.join();
        }
        unsafe {
            if self.show_event != 0 {
                CloseHandle(self.show_event);
            }
            if self.mutex_handle != 0 {
                CloseHandle(self.mutex_handle);
            }
        }
    }
}

#[cfg(not(windows))]
struct SingleInstanceGuard;

#[cfg(not(windows))]
impl SingleInstanceGuard {
    fn acquire_or_signal_existing() -> Option<Self> {
        Some(Self)
    }
    fn start_watcher(&mut self, _main_hwnd: isize, _ctx: egui::Context) {}
    fn poll_show_requested(&self) -> bool {
        false
    }
}

#[cfg(windows)]
struct ProcessJob {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
impl ProcessJob {
    fn new() -> Self {
        use std::ptr::null;
        use windows_sys::Win32::System::JobObjects::*;
        unsafe {
            let handle = CreateJobObjectW(null(), null());
            if handle != 0 {
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const _,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
            }
            Self { handle }
        }
    }

    fn assign(&self, raw_handle: std::os::windows::io::RawHandle) {
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        if self.handle != 0 {
            unsafe {
                AssignProcessToJobObject(self.handle, raw_handle as _);
            }
        }
    }
}

#[cfg(windows)]
impl Drop for ProcessJob {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        if self.handle != 0 {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(not(windows))]
struct ProcessJob;

#[cfg(not(windows))]
impl ProcessJob {
    fn new() -> Self {
        Self
    }
    #[allow(dead_code)]
    fn assign(&self, _raw_handle: std::os::windows::io::RawHandle) {}
}

#[derive(Clone, Debug)]
struct QuestRewardsSummary {
    completed_quests: Vec<String>,
    skipped_quests: Vec<(String, String)>,
}

struct RunningProcess {
    game: ActiveGame,
    child: Child,
}

impl RunningProcess {
    fn replace_with(&mut self, cmd: &mut Command, game: ActiveGame, job: &ProcessJob) -> std::io::Result<()> {
        let mut child = cmd.spawn()?;
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            job.assign(child.as_raw_handle());
        }
        let ready = child.try_wait().and_then(|status| match status {
            Some(status) => Err(std::io::Error::other(format!("Process exited: {status}"))),
            None => self.child.kill(),
        });
        if let Err(err) = ready {
            let _ = child.kill();
            let _ = child.wait();
            return Err(err);
        }
        let _ = self.child.wait();
        *self = Self { game, child };
        Ok(())
    }
}

struct GameFarmerApp {
    options: Options,
    remember_token: bool,
    settings_view: SettingsView,
    dashboard: dashboard::Dashboard,
    // Windows Job Object для гарантированного закрытия игр при выходе
    job_object: ProcessJob,

    // Настройки интерфейса
    language: Language,
    ui_scale: UiScale,

    // Режим работы
    app_mode: AppMode,
    prev_mode: AppMode,
    show_logs_drawer: bool,

    // База игр и кэш иконок Discord
    all_games: Vec<DbGame>,
    search_query: String,
    last_search_query: String,
    focus_search_requested: bool,
    filtered_indices: Vec<usize>,
    icon_cache: icon_cache::IconCache,
    detectable_sync_rx: Option<std::sync::mpsc::Receiver<db_sync::DetectableSyncEvent>>,

    // Время работы (в минутах)
    interval_minutes: u32,

    // Настройки для режима рандома
    batch_size: usize,
    exclude_running_pc_games: bool,
    farmed_history_names: HashSet<String>,
    favorite_games: HashSet<String>,
    random_only_favorites: bool,
    filter_only_favorites: bool,
    detected_pc_processes: HashSet<String>,

    // Текущее состояние работы
    session: Session,

    // Список активных запущенных процессов
    running_processes: Vec<RunningProcess>,

    // Циклическая ротация Discord IPC внутри запущенной пачки
    current_ipc_index: usize,
    last_ipc_rotation: Instant,
    last_ipc_keepalive: Instant,

    // Журнал
    logs: Vec<String>,

    // Сохраненное состояние настроек для автосохранения
    saved_settings: AppSettings,
    save_retry: Option<Instant>,

    // IPC клиент Discord Rich Presence
    discord_ipc: DiscordIpc,

    // Автоматический Heartbeat для квестов Discord и вкладка «Квесты»
    discord_token: Option<String>,
    stored_encrypted_token: Option<String>,
    token_input: String,
    token_revealed: bool,
    token_status: Option<(bool, String)>,
    token_action_rx: Option<std::sync::mpsc::Receiver<quest_api::TokenActionEvent>>,
    quest_stop_signal: Option<Arc<AtomicBool>>,
    worker: WorkerMessages,
    active_quest_status: Option<String>,
    active_quest_id: Option<String>,
    active_quest_exe_label: Option<String>,
    quests_list: Vec<quest_api::DiscordQuestItem>,
    quests_loading: bool,
    quests_error: Option<String>,
    quests_enrolling_id: Option<String>,
    quests_filter: QuestFilter,
    quests_hide_completed: bool,
    quest_rewards_banner: Option<QuestRewardsSummary>,
    account_cancel: Arc<AtomicBool>,
    quests_event_tx: std::sync::mpsc::Sender<quest_api::QuestsSyncEvent>,
    quests_event_rx: std::sync::mpsc::Receiver<quest_api::QuestsSyncEvent>,
    anti_pause_active: bool,
    discord_client_status: anti_pause::DiscordClientStatus,
    ipc_status: discord_ipc::IpcStatus,
    last_discord_status_refresh: Instant,

    // Онбординг, режим работы, свои игры и уведомление по таймеру
    onboarding_completed: bool,
    show_onboarding_modal: bool,
    operating_mode: OperatingMode,
    show_phoenix_token_modal: bool,
    pending_phoenix_activate: bool,
    phoenix_verified_ready: bool,
    phoenix_guide_step: usize,
    phoenix_guide_zoomed: bool,
    phoenix_guide_textures: [Option<egui::TextureHandle>; 4],
    custom_games: Vec<DbGame>,
    show_add_game_modal: bool,
    add_game_name: String,
    add_game_exe: String,
    add_game_id: String,
    add_game_status: Option<(bool, String)>,
    add_game_lookup_rx: Option<std::sync::mpsc::Receiver<Result<db_sync::PublicAppRpcInfo, String>>>,
    add_game_pc_processes: Vec<String>,
    timer_attention_pending: bool,

    // Автообновление
    updater: AutoUpdater,

    // Системный трей и single-instance guard
    minimize_to_tray: bool,
    windows_autostart: bool,
    is_quitting: bool,
    is_hidden_to_tray: bool,
    main_hwnd: isize,
    tray_manager: Option<tray::TrayManager>,
    single_instance: Option<SingleInstanceGuard>,

    // 2.5D параллакс-фон
    parallax_theme: parallax::ParallaxTheme,
    parallax_backdrop: parallax::ParallaxBackdrop,
    catalog_scroll_y: f32,
    random_batch_scroll_y: f32,
    quests_scroll_y: f32,
    settings_scroll_y: f32,
}

impl Default for GameFarmerApp {
    fn default() -> Self {
        AutoUpdater::cleanup_previous_update();
        let _ = Self::find_dummy_executable();
        let mut updater = AutoUpdater::new();
        updater.check_github_update();

        let path = AppSettings::file_path();
        let settings = AppSettings::load_from(&path);
        let load_failed = settings.is_err();
        let mut app = Self::from_settings(settings.unwrap_or_default(), updater);
        app.dashboard = dashboard::Dashboard::load(&path.with_file_name("activity.json"));
        if load_failed || (!path.exists() && app.saved_settings.save_to(&path).is_err()) {
            app.settings_view.load_failed = true;
            app.add_log("settings.json: load/save error");
            app.show_logs_drawer = true;
        }
        app.init_profiles();
        app
    }
}

impl GameFarmerApp {
    fn from_settings(loaded_settings: AppSettings, updater: AutoUpdater) -> Self {
        let initial_operating_mode = loaded_settings.resolved_operating_mode();
        let remember_token = loaded_settings.remember_token
            .unwrap_or(loaded_settings.discord_token.is_some());
        let raw_stored_token = if remember_token && initial_operating_mode.allow_api() {
            loaded_settings
                .discord_token
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        } else {
            None
        };
        let initial_token = raw_stored_token.and_then(quest_api::decrypt_token_from_storage);
        // Если токен лежал в открытом виде (без dpapi:), сразу перешифровываем его для автосохранения
        let initial_encrypted_token = match (raw_stored_token, initial_token.as_deref()) {
            (Some(raw), Some(_)) if raw.starts_with("dpapi:") => Some(raw.to_string()),
            (_, Some(plain)) => quest_api::encrypt_token_for_storage(plain),
            _ => None,
        };
        let custom_games = db_sync::load_custom_games();
        let all_games = db_sync::load_initial_games(GAMES_DB_RAW, clean_game_name);
        let total_db_count = all_games.len();

        let init_t = get_i18n(loaded_settings.language);
        let discord_ipc = DiscordIpc::new();
        let ipc_status = discord_ipc.status();
        let discord_client_status = anti_pause::detect_discord_client_status();
        let ipc_info = if ipc_status.available_pipes.is_empty() {
            "нет".to_string()
        } else {
            ipc_status
                .available_pipes
                .iter()
                .map(|p| format!("discord-ipc-{}", p))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let logs = vec![
            format!(
                "[{}] {}",
                Local::now().format("%H:%M:%S"),
                init_t.log_db_loaded.replace("{1}", &total_db_count.to_string())
            ),
            format!(
                "[{}] {} {} | {} {}",
                Local::now().format("%H:%M:%S"),
                init_t.discord_client_label,
                discord_client_status.format_summary(init_t.discord_client_not_found),
                init_t.ipc_pipe_label,
                ipc_info
            ),
        ];

        let (quests_event_tx, quests_event_rx) = std::sync::mpsc::channel();

        Self {
            options: loaded_settings.options.validated(),
            remember_token,
            settings_view: SettingsView::default(),
            dashboard: dashboard::Dashboard::default(),
            job_object: ProcessJob::new(),
            language: loaded_settings.language,
            ui_scale: loaded_settings.ui_scale,
            app_mode: AppMode::SingleGame,
            prev_mode: AppMode::SingleGame,
            show_logs_drawer: false,
            all_games,
            search_query: String::new(),
            last_search_query: String::new(),
            focus_search_requested: false,
            filtered_indices: Vec::new(),
            icon_cache: icon_cache::IconCache::new(db_sync::load_cached_icon_meta()),
            detectable_sync_rx: None,
            interval_minutes: loaded_settings.interval_minutes,
            batch_size: loaded_settings.batch_size,
            exclude_running_pc_games: loaded_settings.exclude_running_pc_games,
            farmed_history_names: loaded_settings.farmed_history.iter().cloned().collect(),
            favorite_games: loaded_settings.favorite_games.iter().cloned().collect(),
            random_only_favorites: loaded_settings.random_only_favorites,
            filter_only_favorites: false,
            detected_pc_processes: HashSet::new(),
            session: Session::default(),
            running_processes: Vec::new(),
            current_ipc_index: 0,
            last_ipc_rotation: Instant::now(),
            last_ipc_keepalive: Instant::now(),
            logs,
            minimize_to_tray: loaded_settings.minimize_to_tray,
            windows_autostart: is_windows_autostart_enabled(),
            is_quitting: false,
            is_hidden_to_tray: false,
            main_hwnd: 0,
            tray_manager: None,
            single_instance: None,
            discord_ipc,
            discord_token: initial_token.clone(),
            stored_encrypted_token: initial_encrypted_token,
            token_input: initial_token.unwrap_or_default(),
            token_revealed: false,
            token_status: None,
            token_action_rx: None,
            quest_stop_signal: None,
            worker: WorkerMessages::default(),
            active_quest_status: None,
            active_quest_id: None,
            active_quest_exe_label: None,
            quests_list: Vec::new(),
            quests_loading: false,
            quests_error: None,
            quests_enrolling_id: None,
            quests_filter: QuestFilter::All,
            quests_hide_completed: false,
            quest_rewards_banner: None,
            account_cancel: Arc::new(AtomicBool::new(false)),
            quests_event_tx,
            quests_event_rx,
            anti_pause_active: anti_pause::is_anti_pause_installed(),
            discord_client_status,
            ipc_status,
            last_discord_status_refresh: Instant::now(),
            onboarding_completed: loaded_settings.onboarding_completed,
            show_onboarding_modal: !loaded_settings.onboarding_completed,
            operating_mode: initial_operating_mode,
            show_phoenix_token_modal: false,
            pending_phoenix_activate: false,
            phoenix_verified_ready: false,
            phoenix_guide_step: 0,
            phoenix_guide_zoomed: false,
            phoenix_guide_textures: [None, None, None, None],
            custom_games,
            show_add_game_modal: false,
            add_game_name: String::new(),
            add_game_exe: String::new(),
            add_game_id: String::new(),
            add_game_status: None,
            add_game_lookup_rx: None,
            add_game_pc_processes: Vec::new(),
            timer_attention_pending: false,
            updater,
            parallax_theme: loaded_settings.resolved_parallax_theme(),
            parallax_backdrop: parallax::ParallaxBackdrop::default(),
            catalog_scroll_y: 0.0,
            random_batch_scroll_y: 0.0,
            quests_scroll_y: 0.0,
            settings_scroll_y: 0.0,
            saved_settings: loaded_settings,
            save_retry: None,
        }
    }
}

impl Drop for GameFarmerApp {
    fn drop(&mut self) {
        self.dashboard.flush();
        self.account_cancel.store(true, Ordering::Release);
        self.stop_all_active_games();
        self.discord_ipc.clear_activity();
        self.persist_settings();
    }
}

fn game_matches_query(name: &str, exe: &str, raw_query: &str) -> bool {
    let q = raw_query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }

    let name_lower = name.to_lowercase();
    let exe_lower = exe.to_lowercase();

    // 0. Если запрос чисто числовой (например "4", "3", "2"):
    // Ищем ТОЛЬКО по названию игры (отсекая x64, win64, wow-64 в путях файлов)!
    if q.chars().all(|c| c.is_numeric()) {
        let clean_name = name_lower.replace([':', '-'], " ");
        let has_word = clean_name.split_whitespace().any(|w| w == q);
        let has_contain = name_lower.contains(&format!(" {}", q)) || name_lower.ends_with(&q);
        return has_word || has_contain;
    }

    // 1. Прямое вхождение подстроки в название игры
    if name_lower.contains(&q) || (!q.contains(char::is_whitespace) && exe_lower.contains(&q)) {
        return true;
    }

    // 1.5. Warcraft: "варкрафт", "вахи", "wow", "вовка", "warcraft"
    if (q.starts_with("варкрафт") || q.starts_with("ворлд оф варкрафт") || q == "warcraft" || q == "wow" || q == "вов" || q == "вовка")
        && (name_lower.contains("warcraft") || exe_lower.contains("wow") || name_lower.contains("frozen throne"))
    {
        let digits: String = q.chars().filter(|c| c.is_numeric()).collect();
        if !digits.is_empty() {
            return name_lower.contains(&digits);
        }
        return true;
    }

    // 1.6. Modern Warfare 4: "modern warfare 4", "модерн варфейр 4", "модернварфеер 4", "mw 4", "mw4"
    if (q.contains("modern warfare 4") || q.contains("модерн варфейр 4") || q.contains("модернварфеер 4") || q.contains("mw4") || q.contains("mw 4"))
        && name_lower.contains("modern warfare") && name_lower.contains("4")
    {
        return true;
    }

    // 2. Обработка запросов для гача-игр: "гачи", "гача", "gacha", "аниме", "anime"
    if q.contains("гач") || q.contains("gacha") || q == "аниме" || q == "anime" {
        let gacha_keywords = [
            "genshin", "honkai", "star rail", "zenless", "wuthering", "nikke",
            "blue archive", "infinity nikki", "reverse: 1999", "solo leveling",
            "endfield", "arknights", "fate", "pgr", "gray raven", "azur lane",
            "snowbreak", "tower of fantasy", "brown dust", "yuanshen", "petit planet"
        ];
        if gacha_keywords.iter().any(|k| name_lower.contains(k) || exe_lower.contains(k)) {
            return true;
        }
    }

    // 2.5. Обработка запросов на квесты и орбсы Discord: "орбсы", "орб", "orbs", "квесты", "quests"
    if q.contains("орб") || q.contains("orb") || q.contains("квест") || q.contains("quest") {
        let quest_titles = [
            "modern warfare 4", "sp26-cod", "world of warcraft: forever", "wowb",
            "where winds meet", "wwm", "basketball null", "basketball", "firefox browser", "firefox",
            "99 nights in the forest", "doors on roblox", "clean crew on roblox", "illegal soccer on roblox", "illegal soccer", "robloxplayerbeta",
            "kobayashi", "magic: the gathering", "mtga",
            "delta force", "arc raiders", "pioneer", "arena breakout",
            "escape the backrooms", "the finals", "marvel rivals", "monster hunter wilds",
            "black ops 6", "genshin", "honkai", "star rail", "zenless", "wuthering",
            "fallout 4", "albion online", "endfield", "overwatch", "apex", "fortnite",
            "valorant", "league of legends"
        ];
        if quest_titles.iter().any(|k| name_lower.contains(k) || exe_lower.contains(k)) {
            return true;
        }
    }

    if (q.contains("баскет") || q.contains("basket"))
        && name_lower.contains("basketball")
    {
        return true;
    }

    if (q.contains("soccer") || q.contains("соккер") || q.contains("illegal") || q.contains("иллегал") || q.contains("футбол"))
        && name_lower.contains("illegal soccer")
    {
        return true;
    }

    if (q.contains("roblox") || q.contains("роблокс"))
        && (name_lower.contains("roblox") || exe_lower.contains("roblox"))
    {
        return true;
    }

    if (q == "лиса" || q.contains("фаерфокс") || q.contains("файрфокс") || q.contains("firefox"))
        && (name_lower.contains("firefox") || exe_lower.contains("firefox"))
    {
        return true;
    }

    if (q.contains("koba") || q.contains("коба") || q.contains("maru") || q.contains("мару")
        || q.contains("star trek") || q.contains("стартрек") || q.contains("стар трек")
        || q.contains("trek") || q.contains("трек")
        || q == "mtg" || q == "мтг" || q.contains("magic") || q.contains("мэджик"))
        && (name_lower.contains("kobayashi") || name_lower.contains("magic: the gathering") || exe_lower.contains("mtga"))
    {
        return true;
    }

    // 3. Обработка синонимов Call of Duty: "cod", "колда", "кол оф дьюти", "код", "call of duty", "mw"
    if (q.starts_with("cod") || q.starts_with("код") || q.starts_with("колд") || q.starts_with("кол оф дь") || q == "call of duty" || q.starts_with("call of duty") || q.starts_with("modern warfare") || q == "mw4" || q == "mw 4")
        && (name_lower.contains("call of duty") || exe_lower.contains("cod") || name_lower.contains("modern warfare"))
    {
        let digits: String = q.chars().filter(|c| c.is_numeric()).collect();
        if !digits.is_empty() {
            return name_lower.contains(&digits) || exe_lower.contains(&digits);
        }
        return true;
    }

    // Слова могут идти в любом порядке. Цифры в путях вроде win64 не учитываем.
    if q.split_whitespace().nth(1).is_some()
        && q.split_whitespace().all(|word| {
            if word.chars().all(char::is_numeric) {
                name_lower.split(|c: char| !c.is_numeric()).any(|n| n == word)
            } else {
                name_lower.contains(word) || exe_lower.contains(word)
            }
        })
    {
        return true;
    }

    // 5. Русские запросы для популярных игр
    if (q == "геншин" || q.starts_with("генш")) && (name_lower.contains("genshin") || exe_lower.contains("genshin")) { return true; }
    if (q == "хонкай" || q == "хср" || q == "стар рейл" || q.starts_with("хонк")) && (name_lower.contains("honkai") || name_lower.contains("star rail")) { return true; }
    if (q == "зенлесс" || q == "ззз" || q == "zzz" || q.starts_with("зенл")) && name_lower.contains("zenless") { return true; }
    if (q == "пет пленет" || q == "пет планет" || q == "петпленет" || q == "петпланет"
        || q == "петит пленет" || q == "петит планет" || q == "пэт пленет" || q == "пэт планет"
        || q.starts_with("пет пл") || q.starts_with("петит пл"))
        && (name_lower.contains("petit planet") || exe_lower.contains("petitplanet"))
    {
        return true;
    }
    if (q == "вува" || q == "wuwa" || q == "вуву" || q.starts_with("вув")) && (name_lower.contains("wuthering") || exe_lower.contains("wuthering")) { return true; }
    if (q == "никке" || q.starts_with("никк")) && (name_lower.contains("nikke") || exe_lower.contains("nikke")) { return true; }
    if (q == "блю архив" || q == "блу архив" || q == "ba") && name_lower.contains("blue archive") { return true; }
    if (q == "варзон" || q == "варзона") && (name_lower.contains("warzone") || name_lower.contains("modern warfare")) { return true; }
    if (q.starts_with("гта") || q.starts_with("gta"))
        && (name_lower.contains("grand theft auto") || exe_lower.contains("gta"))
    {
        let digits: String = q.chars().filter(|c| c.is_numeric()).collect();
        if digits == "6" || q.ends_with("vi") {
            return name_lower.contains(" vi") || name_lower.ends_with("vi") || exe_lower.contains("gta6");
        }
        if digits == "5" || q.ends_with(" v") {
            return name_lower.contains(" v") || exe_lower.contains("gta5") || name_lower.contains("online");
        }
        if digits == "4" || q.ends_with("iv") {
            return name_lower.contains(" iv") || exe_lower.contains("gta4") || exe_lower.contains("gtaiv");
        }
        if digits == "3" || q.ends_with("iii") {
            return name_lower.contains(" iii") || exe_lower.contains("gta3");
        }
        if !digits.is_empty() {
            return name_lower.contains(&digits) || exe_lower.contains(&digits);
        }
        return true;
    }
    if (q == "кс" || q == "ксочка" || q == "контра" || q == "кс2") && (name_lower.contains("counter-strike") || exe_lower.contains("cs")) { return true; }
    if (q == "дота" || q == "дотка") && name_lower.contains("dota") { return true; }
    if (q == "ведьмак") && name_lower.contains("witcher") { return true; }
    if (q == "киберпанк") && name_lower.contains("cyberpunk") { return true; }

    false
}

fn sanitize_title_symbols(s: &str) -> String {
    let mut out = s.to_string();
    out = out.replace(['\u{200B}', '\u{FEFF}'], "");
    out = out.replace(['™', '®', '©'], "");
    out = out.replace(['–', '—', '−'], "-");
    out = out.replace(['‘', '’', '`'], "'");
    out = out.replace(['“', '”', '„', '«', '»'], "\"");
    out = out.replace('＆', "&");
    out = out.replace('•', " - ");
    out = out.replace('⁵', "5");
    out = out.replace('Ⅲ', "3");
    out = out.replace('∞', "Infinity");
    out = out.replace('π', "Pi");
    out = out.replace('💥', "");

    // Удаляем ведущие спецсимволы (#, ', ., // и т.д.) в начале названия игры
    let trimmed = out.trim_start_matches(|c: char| !c.is_alphanumeric());
    if !trimmed.trim().is_empty() {
        out = trimmed.to_string();
    }
    out
}

fn is_cjk_or_unsupported(c: char) -> bool {
    matches!(c,
        '\u{4e00}'..='\u{9fff}' |
        '\u{3400}'..='\u{4dbf}' |
        '\u{3040}'..='\u{309f}' |
        '\u{30a0}'..='\u{30ff}' |
        '\u{ac00}'..='\u{d7af}' |
        '\u{1100}'..='\u{11ff}' |
        '\u{3000}'..='\u{303f}' |
        '\u{ff00}'..='\u{ffef}'
    )
}

fn clean_game_name(raw_name: &str, exe: &str) -> String {
    let sanitized = sanitize_title_symbols(raw_name);

    if !sanitized.chars().any(is_cjk_or_unsupported) {
        let clean = sanitized.trim().to_string();
        if !clean.is_empty() {
            return clean;
        }
    }

    // Попытка 1: извлечь латинскую или кириллическую часть из исходного названия
    let filtered_chars: String = sanitized
        .chars()
        .map(|c| if is_cjk_or_unsupported(c) { ' ' } else { c })
        .collect();

    let cleaned_part = filtered_chars
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(|c: char| !c.is_alphanumeric())
        .trim()
        .to_string();

    if cleaned_part.chars().filter(|c| c.is_alphabetic()).count() >= 3 {
        return cleaned_part;
    }

    // Попытка 2: извлечь читаемое имя из пути или имени .exe файла
    let normalized = exe.replace('\\', "/");
    let parts: Vec<&str> = normalized.split('/').collect();

    let mut candidate = String::new();
    for p in &parts {
        let clean = p.trim_end_matches(".exe")
            .replace(['_', '-'], " ")
            .trim()
            .to_string();
        let clean_lower = clean.to_lowercase();
        if !clean.is_empty()
            && !clean_lower.starts_with("win64")
            && !clean_lower.starts_with("binaries")
            && !clean_lower.starts_with("shipping")
        {
            candidate = clean;
            break;
        }
    }

    if candidate.is_empty() {
        if let Some(last) = parts.last() {
            candidate = last.trim_end_matches(".exe").replace(['_', '-'], " ").trim().to_string();
        }
    }

    // Title Case (каждое слово с большой буквы)
    let title_cased = candidate
        .split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ");

    if title_cased.is_empty() {
        raw_name.trim().to_string()
    } else {
        title_cased
    }
}

impl GameFarmerApp {
    pub fn init_tray(&mut self, ctx: egui::Context, main_hwnd: isize) {
        self.main_hwnd = main_hwnd;
        let ipc_for_quit = self.discord_ipc.clone();
        let on_hidden_quit = Arc::new(move || {
            ipc_for_quit.clear_activity_and_wait(Duration::from_millis(300));
            std::process::exit(0);
        });
        match tray::TrayManager::new(
            ICON_RGBA,
            64,
            64,
            ctx,
            main_hwnd,
            self.language,
            on_hidden_quit,
        ) {
            Ok(tm) => {
                self.tray_manager = Some(tm);
            }
            Err(e) => {
                self.add_log(&format!("⚠️ Системный трей: {}", e));
            }
        }
    }

    pub(crate) fn hide_to_tray(&mut self, ctx: &egui::Context) {
        if self.tray_manager.is_none() {
            return;
        }
        self.mask_private();
        self.is_hidden_to_tray = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    pub(crate) fn show_from_tray(&mut self, ctx: &egui::Context) {
        self.is_hidden_to_tray = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    /// Передаёт процессу-заглушке путь к PNG иконке игры (и запасную палитру) для окна в панели задач.
    fn configure_stub_icon_env(&mut self, cmd: &mut Command, game_name: &str, app_id: &str) {
        if !app_id.is_empty() {
            self.icon_cache.ensure_requested(app_id);
            cmd.env("DGF_ICON_PNG", self.icon_cache.png_path(app_id));
        }
        let (bg, fg) = theme::monogram_palette(game_name);
        cmd.env("DGF_ICON_BG", format!("{},{},{}", bg.r(), bg.g(), bg.b()));
        cmd.env("DGF_ICON_FG", format!("{},{},{}", fg.r(), fg.g(), fg.b()));
    }

    pub(crate) fn open_add_game_modal(&mut self) {
        let mut procs: Vec<String> = get_running_process_names()
            .into_iter()
            .filter(|p| p.ends_with(".exe"))
            .collect();
        procs.sort();
        procs.dedup();
        self.add_game_pc_processes = procs;
        self.add_game_status = None;
        self.show_add_game_modal = true;
    }

    pub(crate) fn open_add_game_modal_prefilled(&mut self, name: String, app_id: String) {
        self.add_game_name = name;
        self.add_game_exe.clear();
        self.add_game_id = app_id;
        self.open_add_game_modal();
    }

    pub(crate) fn add_or_update_custom_game(
        &mut self,
        name: String,
        exe: String,
        app_id: String,
    ) -> Result<(), String> {
        let clean_name = name.trim().to_string();
        let clean_exe = Self::clean_exe_name(&exe);
        let clean_id = app_id.trim().to_string();

        if clean_name.is_empty() {
            return Err("Укажите название игры".to_string());
        }
        if !Self::is_detectable_win_exe(&clean_exe) && clean_id.is_empty() {
            return Err("Укажите имя файла .exe или App ID".to_string());
        }
        if !clean_id.is_empty() && !clean_id.chars().all(|c| c.is_ascii_digit()) {
            return Err("App ID должен состоять только из цифр".to_string());
        }

        let new_entry = DbGame {
            name: clean_name.clone(),
            exe: clean_exe,
            id: clean_id.clone(),
        };

        if let Some(existing) = self.custom_games.iter_mut().find(|g| {
            (!clean_id.is_empty() && g.id == clean_id)
                || g.name.eq_ignore_ascii_case(&clean_name)
        }) {
            *existing = new_entry.clone();
        } else {
            self.custom_games.push(new_entry.clone());
        }

        db_sync::save_custom_games(&self.custom_games)?;
        let current = std::mem::take(&mut self.all_games);
        let (merged, _) = db_sync::merge_games(self.custom_games.clone(), current, clean_game_name);
        self.all_games = merged;
        self.dashboard.invalidate_catalog();
        self.last_search_query.clear();
        if !clean_id.is_empty() {
            self.icon_cache.ensure_requested(&clean_id);
        }
        let t = get_i18n(self.language);
        self.add_log(&t.add_game_saved_log.replace("{1}", &clean_name));
        Ok(())
    }

    pub(crate) fn remove_custom_game(&mut self, name: &str, exe: &str) {
        self.custom_games
            .retain(|g| !(g.name.eq_ignore_ascii_case(name) && g.exe.eq_ignore_ascii_case(exe)));
        let _ = db_sync::save_custom_games(&self.custom_games);
        self.all_games
            .retain(|g| !(g.name.eq_ignore_ascii_case(name) && g.exe.eq_ignore_ascii_case(exe)));
        let current = std::mem::take(&mut self.all_games);
        let (merged, _) = db_sync::merge_games(self.custom_games.clone(), current, clean_game_name);
        self.all_games = merged;
        self.dashboard.invalidate_catalog();
        self.last_search_query.clear();
    }

    pub(crate) fn start_detectable_sync(&mut self, ctx: egui::Context) {
        if self.detectable_sync_rx.is_some() {
            return;
        }
        self.detectable_sync_rx = Some(db_sync::spawn_detectable_sync(ctx));
    }

    pub(crate) fn start_quests_sync(&mut self, ctx: egui::Context) {
        if !self.operating_mode.allow_api() || self.quests_loading {
            return;
        }
        self.quests_loading = true;
        self.quests_error = None;
        let cached_token = self.discord_token.clone();
        let allow_local = self.operating_mode.allow_local_token_extract() && !self.settings_view.forgotten;
        let tx = self.quests_event_tx.clone();
        let rx = quest_api::spawn_quests_sync(cached_token, allow_local, ctx.clone(), self.account_cancel.clone());
        std::thread::spawn(move || {
            if let Ok(ev) = rx.recv() {
                let _ = tx.send(ev);
                ctx.request_repaint();
            }
        });
    }

    pub(crate) fn accept_discord_quest(&mut self, quest_id: String, ctx: egui::Context) {
        if !self.operating_mode.allow_api() {
            return;
        }
        let Some(token) = self.discord_token.clone() else {
            return;
        };
        if self.quests_enrolling_id.is_some() {
            return;
        }
        self.quests_enrolling_id = Some(quest_id.clone());
        quest_api::spawn_enroll_quest(token, quest_id, ctx, self.quests_event_tx.clone(), self.account_cancel.clone());
    }

    pub(crate) fn launch_discord_quest(
        &mut self,
        quest: quest_api::DiscordQuestItem,
        run_video: bool,
        ctx: egui::Context,
    ) {
        if !self.operating_mode.allow_api() {
            return;
        }
        if run_video {
            let Some(token) = self.discord_token.clone() else { return };
            let Some(ref vtask) = quest.video_task else {
                return;
            };
            let rem_secs = vtask.target_seconds.saturating_sub(vtask.current_seconds);
            let needed_mins = (rem_secs.div_ceil(60) as u32 + 1).clamp(2, 120);
            if self.interval_minutes < needed_mins {
                self.interval_minutes = needed_mins;
                let t = get_i18n(self.language);
                self.add_log(&t.log_timer_extended.replace("{1}", &needed_mins.to_string()));
            }

            self.stop_all_active_games();
            self.discord_ipc.clear_activity();
            self.app_mode = AppMode::Quests;
            self.active_quest_id = Some(quest.quest_id.clone());
            self.session.start(RunKind::Single, Instant::now());

            let t = get_i18n(self.language);
            self.add_log(&t.log_quest_video_started.replace("{1}", &quest.quest_name));

            let stop_sig = Arc::new(AtomicBool::new(false));
            self.quest_stop_signal = Some(Arc::clone(&stop_sig));
            quest_api::spawn_video_quest_worker(
                token, quest, stop_sig, self.worker.logs.clone(), self.worker.events.clone(), ctx,
            );
            return;
        }

        let Some(ref ptask) = quest.play_task else {
            return;
        };
        let rem_secs = ptask.target_seconds.saturating_sub(ptask.current_seconds);
        let needed_mins = (rem_secs.div_ceil(60) as u32 + 2).clamp(2, 120);
        if self.interval_minutes < needed_mins {
            self.interval_minutes = needed_mins;
            let t = get_i18n(self.language);
            self.add_log(&t.log_timer_extended.replace("{1}", &needed_mins.to_string()));
        }

        let (g_name, g_exe, g_id) = self.resolve_game_for_play_quest(&quest);
        let exe_lbl = if g_exe.is_empty() {
            g_name.clone()
        } else {
            Self::clean_exe_name(&g_exe)
        };

        self.launch_single_game_with_ctx(g_name, g_exe, g_id, Some(ctx), Some(quest.quest_id));
        self.active_quest_exe_label = Some(exe_lbl);
        self.app_mode = AppMode::Quests;
    }

    pub(crate) fn resolved_play_exe_for_quest(
        &self,
        quest: &quest_api::DiscordQuestItem,
    ) -> Option<String> {
        let (_, g_exe, _) = self.resolve_game_for_play_quest(quest);
        let clean = Self::clean_exe_name(&g_exe);
        Self::is_detectable_win_exe(&clean).then_some(clean)
    }

    fn resolve_game_for_play_quest(&self, quest: &quest_api::DiscordQuestItem) -> (String, String, String) {
        let Some(ref ptask) = quest.play_task else {
            return (quest.game_title.clone(), String::new(), quest.app_id.clone());
        };
        let target_app_id = if ptask.app_id.is_empty() {
            quest.app_id.clone()
        } else {
            ptask.app_id.clone()
        };

        let matched = (!target_app_id.is_empty())
            .then(|| {
                self.all_games
                    .iter()
                    .find(|g| g.id == target_app_id && Self::is_detectable_win_exe(&g.exe))
                    .or_else(|| self.all_games.iter().find(|g| g.id == target_app_id))
            })
            .flatten()
            .or_else(|| {
                let title_lower = quest.game_title.to_lowercase();
                self.all_games.iter().find(|g| {
                    !title_lower.is_empty()
                        && g.name.to_lowercase() == title_lower
                        && Self::is_detectable_win_exe(&g.exe)
                })
            })
            .cloned();

        match matched {
            Some(g) => (
                g.name,
                g.exe,
                if g.id.is_empty() { target_app_id } else { g.id },
            ),
            None => (quest.game_title.clone(), String::new(), target_app_id),
        }
    }

    pub(crate) fn launch_all_quests(&mut self, ctx: egui::Context) {
        if !self.operating_mode.allow_api() {
            return;
        }
        let Some(token) = self.discord_token.clone() else {
            return;
        };

        let pending: Vec<quest_api::DiscordQuestItem> = self
            .quests_list
            .iter()
            .filter(|q| !q.completed)
            .cloned()
            .collect();
        if pending.is_empty() {
            return;
        }

        let t = get_i18n(self.language);
        let dummy_exe = Self::find_dummy_executable();
        let mut plan: Vec<quest_api::AllQuestPlanItem> = Vec::new();
        let mut initial_skipped: Vec<(String, String)> = Vec::new();

        for q in pending {
            if q.has_video() {
                // Вариант 1A: при наличии видео и игры предпочитаем видео (быстрее)
                plan.push(quest_api::AllQuestPlanItem {
                    quest: q,
                    play_spec: None,
                });
            } else if q.is_stream_only() {
                initial_skipped.push((q.quest_name.clone(), t.quest_skip_stream.to_string()));
            } else if q.has_runnable_play() {
                let (raw_name, g_exe, g_id) = self.resolve_game_for_play_quest(&q);
                let clean_title = if let Some(idx) = raw_name.find('[') {
                    raw_name[..idx].trim().to_string()
                } else {
                    raw_name
                };
                let clean_exe = Self::clean_exe_name(&g_exe);
                let stub_path = dummy_exe
                    .as_ref()
                    .map(|d| Self::prepare_game_stub(d, &clean_exe));
                if !g_id.is_empty() {
                    self.icon_cache.ensure_requested(&g_id);
                }
                let icon_png_path = if g_id.is_empty() {
                    None
                } else {
                    Some(self.icon_cache.png_path(&g_id))
                };
                let (bg, fg) = theme::monogram_palette(&clean_title);
                plan.push(quest_api::AllQuestPlanItem {
                    quest: q,
                    play_spec: Some(quest_api::PlayQuestLaunchSpec {
                        game_name: clean_title,
                        exe_name: clean_exe,
                        app_id: g_id,
                        stub_path,
                        icon_png_path,
                        icon_bg: format!("{},{},{}", bg.r(), bg.g(), bg.b()),
                        icon_fg: format!("{},{},{}", fg.r(), fg.g(), fg.b()),
                    }),
                });
            } else if q.is_achievement_only() {
                if !q.enrolled {
                    plan.push(quest_api::AllQuestPlanItem {
                        quest: q,
                        play_spec: None,
                    });
                } else {
                    initial_skipped.push((q.quest_name.clone(), t.quest_skip_achievement.to_string()));
                }
            } else {
                let reason = q
                    .other_task_label
                    .clone()
                    .unwrap_or_else(|| "unsupported".to_string());
                initial_skipped.push((q.quest_name.clone(), reason));
            }
        }

        if !initial_skipped.is_empty() {
            self.add_log(&t.log_all_quests_skipped.replace("{1}", &initial_skipped.len().to_string()));
        }
        if plan.is_empty() {
            if !initial_skipped.is_empty() {
                self.quest_rewards_banner = Some(QuestRewardsSummary {
                    completed_quests: Vec::new(),
                    skipped_quests: initial_skipped,
                });
            }
            return;
        }

        self.stop_all_active_games();
        self.discord_ipc.clear_activity();
        self.quest_rewards_banner = None;
        self.app_mode = AppMode::Quests;
        self.session.start(RunKind::Queue, Instant::now());

        self.add_log(&t.log_all_quests_started.replace("{1}", &plan.len().to_string()));

        let stop_sig = Arc::new(AtomicBool::new(false));
        self.quest_stop_signal = Some(Arc::clone(&stop_sig));

        #[cfg(windows)]
        let job_handle_raw = self.job_object.handle;
        #[cfg(not(windows))]
        let job_handle_raw = 0isize;

        let cfg = quest_api::AllQuestsBatchConfig {
            token,
            plan,
            initial_skipped,
            stop_signal: stop_sig,
            status_sender: self.worker.logs.clone(),
            event_sender: self.worker.events.clone(),
            discord_ipc: self.discord_ipc.clone(),
            job_handle_raw,
            stall_skip_reason: t.quest_skip_stalled.to_string(),
            achievement_skip_reason: t.quest_skip_achievement.to_string(),
            ctx,
        };
        quest_api::spawn_all_quests_worker(cfg);
    }

    fn add_log(&mut self, text: &str) {
        let time_str = Local::now().format("%H:%M:%S").to_string();
        let safe = self.redact(text);
        self.logs.push(format!("[{}] {}", time_str, safe));
        if self.logs.len() > 100 {
            self.logs.remove(0);
        }
    }

    /// Поиск исходного файла dummy_game.exe
    fn find_dummy_executable() -> Option<PathBuf> {
        if let Ok(curr_exe) = std::env::current_exe() {
            if let Some(parent) = curr_exe.parent() {
                let candidate = parent.join("dummy_game.exe");
                if candidate.exists() {
                    // Синхронизируем локальный dummy_game.exe с вшитым при обновлении portable-версии
                    if std::fs::read(&candidate).ok().as_deref() != Some(EMBEDDED_DUMMY_GAME) {
                        let _ = std::fs::write(&candidate, EMBEDDED_DUMMY_GAME);
                    }
                    return Some(candidate);
                }
                // Автоматическое самоизвлечение встроенного dummy_game.exe
                if std::fs::write(&candidate, EMBEDDED_DUMMY_GAME).is_ok() {
                    return Some(candidate);
                }
            }
        }
        let debug_path = Path::new("target/debug/dummy_game.exe");
        if debug_path.exists() {
            return Some(debug_path.to_path_buf());
        }
        let release_path = Path::new("target/release/dummy_game.exe");
        if release_path.exists() {
            return Some(release_path.to_path_buf());
        }
        let root_path = Path::new("dummy_game.exe");
        if root_path.exists() {
            return Some(root_path.to_path_buf());
        }
        None
    }

    fn clean_exe_name(exe: &str) -> String {
        exe.trim().replace(['<', '>'], "")
    }

    /// Проверяет, что запись указывает на исполняемый .exe, распознаваемый Discord RunningGameStore.
    fn is_detectable_win_exe(exe: &str) -> bool {
        let clean = Self::clean_exe_name(exe);
        !clean.is_empty() && clean.to_lowercase().ends_with(".exe")
    }

    /// Всегда хранит stubs рядом с исполняемым файлом, независимо от текущей рабочей директории.
    fn resolve_stubs_dir() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("stubs")))
            .unwrap_or_else(|| PathBuf::from("stubs"))
    }

    /// Проверяет побайтовое совпадение двух файлов (при равном размере).
    fn files_identical(a: &Path, b: &Path) -> bool {
        let (Ok(ma), Ok(mb)) = (std::fs::metadata(a), std::fs::metadata(b)) else {
            return false;
        };
        if ma.len() != mb.len() {
            return false;
        }
        matches!((std::fs::read(a), std::fs::read(b)), (Ok(ba), Ok(bb)) if ba == bb)
    }

    /// Копирует `dummy_exe` в `stub_path`, если заглушка отсутствует или отличается от актуального билда.
    fn sync_stub_file(dummy_exe: &Path, stub_path: &Path) -> bool {
        if let Some(parent) = stub_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if Self::files_identical(stub_path, dummy_exe) {
            return false;
        }
        std::fs::copy(dummy_exe, stub_path).is_ok()
    }

    /// Готовит копию dummy_game.exe с именем целевого Win32 .exe игры; иначе возвращает dummy_exe.
    fn prepare_game_stub(dummy_exe: &Path, clean_exe: &str) -> PathBuf {
        if !Self::is_detectable_win_exe(clean_exe) {
            return dummy_exe.to_path_buf();
        }
        let stubs_dir = Self::resolve_stubs_dir();
        let stub_path = stubs_dir.join(clean_exe);
        let _ = Self::sync_stub_file(dummy_exe, &stub_path);
        stub_path
    }

    /// Подбирает кандидатов для пачки: только игры с валидным App ID и Win32 .exe.
    fn batch_candidates(&self, exclude_names: Option<&HashSet<String>>) -> (Vec<DbGame>, Vec<String>) {
        let mut excluded_on_pc = Vec::new();
        let candidates = self
            .all_games
            .iter()
            .filter(|g| exclude_names.is_none_or(|set| !set.contains(&g.name)))
            .filter(|g| {
                if self.random_only_favorites
                    && !self.favorite_games.is_empty()
                    && !self.favorite_games.contains(&g.name)
                {
                    return false;
                }
                if g.id.is_empty() || !Self::is_detectable_win_exe(&g.exe) {
                    return false;
                }
                let clean = Self::clean_exe_name(&g.exe);
                let exe_lower = Path::new(&clean)
                    .file_name()
                    .and_then(|f| f.to_str())
                    .unwrap_or(&clean)
                    .to_lowercase();

                if self.exclude_running_pc_games && self.detected_pc_processes.contains(&exe_lower) {
                    if !excluded_on_pc.contains(&exe_lower) {
                        excluded_on_pc.push(exe_lower);
                    }
                    return false;
                }
                true
            })
            .cloned()
            .collect();
        (candidates, excluded_on_pc)
    }

    fn cancel_quest_worker(&mut self) {
        if let Some(sig) = self.quest_stop_signal.take() {
            sig.store(true, Ordering::Release);
        }
        self.worker = WorkerMessages::default();
        self.active_quest_status = None;
        self.active_quest_id = None;
        self.active_quest_exe_label = None;
    }

    /// Остановка ВСЕХ запущенных процессов без блокировки UI-потока
    fn stop_all_active_games(&mut self) {
        self.current_ipc_index = 0;
        self.session.stop(Instant::now());
        self.cancel_quest_worker();
        let mut drained = std::mem::take(&mut self.running_processes);
        for rp in &mut drained {
            let _ = rp.child.kill();
        }
        if !drained.is_empty() {
            std::thread::spawn(move || {
                for mut rp in drained {
                    let _ = rp.child.wait();
                }
            });
        }
    }

    /// Запуск одной конкретной игры на выбранное время
    fn launch_single_game(&mut self, name: String, exe: String, app_id: String) {
        self.launch_single_game_with_ctx(name, exe, app_id, None, None);
    }

    fn launch_single_game_with_ctx(
        &mut self,
        name: String,
        exe: String,
        app_id: String,
        ui_ctx: Option<egui::Context>,
        explicit_quest_id: Option<String>,
    ) {
        self.stop_all_active_games();
        self.discord_ipc.clear_activity();
        self.app_mode = AppMode::SingleGame;
        self.active_quest_id = explicit_quest_id;
        self.last_ipc_keepalive = Instant::now();

        let clean_title = if let Some(idx) = name.find('[') {
            name[..idx].trim().to_string()
        } else {
            name.clone()
        };

        // 1. Запускаем stub-процесс (для Windows-хуков Discord и прохождения квестов)
        let dummy_exe = match Self::find_dummy_executable() {
            Some(p) => p,
            None => {
                if !app_id.is_empty() {
                    self.discord_ipc.set_activity(&app_id, &clean_title, "In Game", None);
                }
                self.add_log("Внимание: dummy_game.exe не найден (активность установлена через Discord IPC)");
                self.session.start(RunKind::Single, Instant::now());
                return;
            }
        };

        let clean_exe = Self::clean_exe_name(&exe);
        let target_stub = Self::prepare_game_stub(&dummy_exe, &clean_exe);
        if !Self::is_detectable_win_exe(&clean_exe) {
            self.add_log(&format!(
                "Внимание: у '{}' нет Win32 .exe ('{}') — Discord увидит только IPC статус, но не процесс для значка/квеста.",
                name, clean_exe
            ));
        }

        let mut cmd = Command::new(&target_stub);
        if let Some(parent) = target_stub.parent() {
            cmd.current_dir(parent);
        }
        self.configure_stub_icon_env(&mut cmd, &clean_title, &app_id);
        cmd.arg(&clean_title);

        match cmd.spawn() {
            Ok(child) => {
                #[cfg(windows)]
                {
                    use std::os::windows::io::AsRawHandle;
                    self.job_object.assign(child.as_raw_handle());
                }
                let child_pid = child.id();
                if !app_id.is_empty() {
                    if discord_ipc::scan_available_ipc_pipes().is_empty() {
                        self.add_log("Внимание: канал Discord IPC (discord-ipc-*) не найден — RPC-статус появится после запуска Discord.");
                    }
                    self.discord_ipc.set_activity(&app_id, &clean_title, "In Game", Some(child_pid));
                }
                self.dashboard.record(&app_id);
                self.running_processes.push(RunningProcess {
                    game: ActiveGame {
                        name: clean_title.clone(),
                        exe_name: clean_exe.clone(),
                        app_id: app_id.clone(),
                    },
                    child,
                });
                self.session.start(RunKind::Single, Instant::now());
                let t = get_i18n(self.language);
                self.add_log(
                    &t.log_launched_single
                        .replace("{1}", &name)
                        .replace("{2}", &self.interval_minutes.to_string())
                        .replace("{3}", &child_pid.to_string()),
                );

                // 2. Асинхронная проверка и запуск Heartbeat-воркера квеста в фоне (только вне безопасного режима)
                if self.operating_mode.allow_api() && !app_id.is_empty() {
                    let cached_token = self.discord_token.clone();
                    let allow_local = self.operating_mode.allow_local_token_extract() && !self.settings_view.forgotten;
                    let current_interval = self.interval_minutes;
                    let stop_sig = Arc::new(AtomicBool::new(false));
                    self.quest_stop_signal = Some(Arc::clone(&stop_sig));
                    let log_tx = self.worker.logs.clone();
                    let ev_tx = self.worker.events.clone();
                    std::thread::spawn(move || {
                        let token = match cached_token {
                            Some(tok) => tok,
                            None => {
                                if !allow_local {
                                    return;
                                }
                                let Some(tok) = quest_api::extract_discord_token() else {
                                    return;
                                };
                                let _ = ev_tx.send(quest_api::QuestsSyncEvent::TokenDiscovered(tok.clone()));
                                tok
                            }
                        };
                        if stop_sig.load(Ordering::Relaxed) {
                            return;
                        }
                        if let Some(quest) = quest_api::get_enrolled_quest(&token, &app_id, &clean_title) {
                            if stop_sig.load(Ordering::Relaxed) {
                                return;
                            }
                            if quest.completed {
                                let _ = log_tx.send(format!(
                                    "✨ '{}' — 100%",
                                    quest.quest_name
                                ));
                            } else {
                                let rem_secs = quest.target_seconds.saturating_sub(quest.current_seconds);
                                let needed_mins = (rem_secs.div_ceil(60) as u32 + 2).clamp(2, 120);
                                if needed_mins > current_interval {
                                    let _ = ev_tx.send(quest_api::QuestsSyncEvent::DurationHint {
                                        needed_minutes: needed_mins,
                                    });
                                }
                                let _ = log_tx.send(format!(
                                    "🎯 '{}' ({}/{}s)",
                                    quest.quest_name, quest.current_seconds, quest.target_seconds
                                ));
                                let handle = quest_api::spawn_quest_heartbeat_worker_with_events(
                                    token,
                                    quest,
                                    stop_sig,
                                    log_tx,
                                    Some(ev_tx),
                                    ui_ctx,
                                );
                                let _ = handle.join();
                            }
                        } else if !stop_sig.load(Ordering::Relaxed) {
                            if let Some(un_quest_name) = quest_api::get_unenrolled_quest_name(&token, &app_id, &clean_title) {
                                let _ = log_tx.send(format!("⚠️ '{}' — not enrolled", un_quest_name));
                            }
                        }
                    });
                }
            }
            Err(e) => {
                if !app_id.is_empty() {
                    self.discord_ipc.set_activity(&app_id, &clean_title, "In Game", None);
                }
                self.add_log(&format!("Ошибка запуска процесса {}: {}", clean_exe, e));
                self.session.start(RunKind::Single, Instant::now());
            }
        }
    }

    /// Запуск пачки случайных игр
    fn launch_random_batch(&mut self) {
        self.stop_all_active_games();
        self.discord_ipc.clear_activity();

        let dummy_exe = match Self::find_dummy_executable() {
            Some(p) => p,
            None => {
                self.add_log("ОШИБКА: dummy_game.exe не найден!");
                return;
            }
        };

        use rand::seq::SliceRandom;
        let mut rng = rand::thread_rng();

        self.detected_pc_processes = get_running_process_names();

        let (candidates, excluded_on_pc) = self.batch_candidates(None);

        if !excluded_on_pc.is_empty() {
            self.add_log(&format!(
                "Исключены запущенные на ПК игры: {}",
                excluded_on_pc.join(", ")
            ));
        }

        let mut unvisited: Vec<DbGame> = candidates
            .iter()
            .filter(|g| !self.farmed_history_names.contains(&g.name))
            .cloned()
            .collect();

        if unvisited.len() < self.batch_size {
            self.farmed_history_names.clear();
            unvisited = candidates.clone();
        }

        unvisited.shuffle(&mut rng);
        let picked: Vec<DbGame> = unvisited.into_iter().take(self.batch_size).collect();

        if picked.is_empty() {
            if self.random_only_favorites && !self.favorite_games.is_empty() {
                self.add_log("В избранном нет игр с .exe из базы Discord (без .exe значок Discord не засчитывает).");
            } else {
                self.add_log("Не найдено подходящих игр с .exe для запуска.");
            }
            return;
        }

        let mut launched_names = Vec::new();

        for db_game in picked {
            let clean_exe = Self::clean_exe_name(&db_game.exe);
            let target_stub = Self::prepare_game_stub(&dummy_exe, &clean_exe);

            let mut cmd = Command::new(&target_stub);
            if let Some(parent) = target_stub.parent() {
                cmd.current_dir(parent);
            }
            self.configure_stub_icon_env(&mut cmd, &db_game.name, &db_game.id);
            cmd.arg(&db_game.name);

            match cmd.spawn() {
                Ok(child) => {
                    #[cfg(windows)]
                    {
                        use std::os::windows::io::AsRawHandle;
                        self.job_object.assign(child.as_raw_handle());
                    }
                    self.farmed_history_names.insert(db_game.name.clone());
                    launched_names.push(db_game.name.clone());
                    self.dashboard.record(&db_game.id);
                    self.running_processes.push(RunningProcess {
                        game: ActiveGame {
                            name: db_game.name.clone(),
                            exe_name: clean_exe,
                            app_id: db_game.id.clone(),
                        },
                        child,
                    });
                }
                Err(e) => {
                    self.add_log(&format!("Ошибка запуска '{}' ({}): {}", db_game.name, clean_exe, e));
                }
            }
        }

        if self.interval_minutes < 6 {
            self.add_log("Внимание: Discord отправляет heartbeat раз в 5 мин — интервал < 6 мин может не засчитаться в значок.");
        }

        self.current_ipc_index = 0;
        self.last_ipc_rotation = Instant::now();

        let Some(first) = self.running_processes.first() else { return };
        let (app_id, game_name, first_pid) = (first.game.app_id.clone(), first.game.name.clone(), first.child.id());
        if !app_id.is_empty() {
            if discord_ipc::scan_available_ipc_pipes().is_empty() {
                self.add_log("Внимание: канал Discord IPC (discord-ipc-*) не найден — RPC-статус появится после запуска Discord.");
            }
            self.discord_ipc.set_activity(&app_id, &game_name, "In Game", Some(first_pid));
        }

        self.session.start(RunKind::Random, Instant::now());
        let t = get_i18n(self.language);
        self.add_log(
            &t.log_batch_started
                .replace("{1}", &self.running_processes.len().to_string())
                .replace("{2}", &self.interval_minutes.to_string()),
        );
    }

    /// Завершение сессии или смена пачки по истечении времени
    fn handle_timer_finished(&mut self, kind: RunKind) {
        let t = get_i18n(self.language);
        match kind {
            RunKind::Single => {
                self.stop_farming();
                self.add_log(t.log_timer_elapsed);
                self.notify(Alert::Timer);
            }
            RunKind::Random => {
                self.add_log(t.log_batch_rotated);
                self.launch_random_batch();
            }
            RunKind::Queue => {} // The queue ends only on its worker's completion event.
        }
    }

    /// Остановка фарма
    fn stop_farming(&mut self) {
        self.stop_all_active_games();
        self.discord_ipc.clear_activity();
        let t = get_i18n(self.language);
        self.add_log(t.log_stopped_all);
    }

    /// Замена одной конкретной игры в запущенной пачке
    fn replace_batch_game(&mut self, idx: usize) {
        if idx >= self.running_processes.len() {
            return;
        }

        let t = get_i18n(self.language);
        let Some(dummy_exe) = Self::find_dummy_executable() else {
            self.add_log(t.log_replace_failed);
            return;
        };
        use rand::seq::SliceRandom;
        let running_names = self.running_processes.iter().map(|rp| rp.game.name.clone()).collect();
        let (candidates, _) = self.batch_candidates(Some(&running_names));
        let Some(new_game) = candidates.choose(&mut rand::thread_rng()) else {
            self.add_log(t.log_replace_failed);
            return;
        };
        let clean_exe = Self::clean_exe_name(&new_game.exe);
        let target_stub = Self::prepare_game_stub(&dummy_exe, &clean_exe);
        if !Self::files_identical(&target_stub, &dummy_exe) {
            self.add_log(t.log_replace_failed);
            return;
        }
        let mut cmd = Command::new(&target_stub);
        if let Some(parent) = target_stub.parent() {
            cmd.current_dir(parent);
        }
        self.configure_stub_icon_env(&mut cmd, &new_game.name, &new_game.id);
        cmd.arg(&new_game.name);
        let game = ActiveGame {
            name: new_game.name.clone(),
            exe_name: clean_exe,
            app_id: new_game.id.clone(),
        };
        let slot = &mut self.running_processes[idx];
        let old_name = slot.game.name.clone();
        if let Err(err) = slot.replace_with(&mut cmd, game, &self.job_object) {
            self.add_log(&format!("{} {}", t.log_replace_failed, err));
            return;
        }
        let new_pid = slot.child.id();
        self.dashboard.record(&new_game.id);
        self.farmed_history_names.insert(new_game.name.clone());
        self.add_log(
            &t.log_batch_replaced
                .replace("{1}", &old_name)
                .replace("{2}", &new_game.name)
                .replace("{3}", &new_pid.to_string()),
        );
        if idx == self.current_ipc_index {
            self.discord_ipc.set_activity(&new_game.id, &new_game.name, "In Game", Some(new_pid));
        }
    }
}

impl GameFarmerApp {
    fn persist_settings(&mut self) {
        if cfg!(test) || self.save_retry.is_some_and(|at| at > Instant::now()) {
            return;
        }
        self.persist_settings_to(&AppSettings::file_path());
    }

    fn persist_settings_to(&mut self, path: &Path) {
        let current_settings = AppSettings {
            options: self.options,
            remember_token: Some(self.remember_token),
            language: self.language,
            ui_scale: self.ui_scale,
            interval_minutes: self.interval_minutes,
            batch_size: self.batch_size,
            exclude_running_pc_games: self.exclude_running_pc_games,
            minimize_to_tray: self.minimize_to_tray,
            farmed_history: self.farmed_history_names.iter().cloned().collect(),
            favorite_games: self.favorite_games.iter().cloned().collect(),
            random_only_favorites: self.random_only_favorites,
            onboarding_completed: self.onboarding_completed,
            safe_no_api_mode: !self.operating_mode.allow_api(),
            operating_mode: Some(self.operating_mode),
            discord_token: if self.remember_token { self.stored_encrypted_token.clone() } else { None },
            parallax_enabled: self.parallax_theme.is_enabled(),
            parallax_theme: Some(self.parallax_theme),
        };
        if current_settings != self.saved_settings || self.settings_view.load_failed && !path.exists() {
            match current_settings.save_to(path) {
                Ok(()) => {
                    self.settings_view.load_failed = false;
                    self.saved_settings = current_settings;
                    self.backup_profile();
                    self.save_retry = None;
                }
                Err(err) => {
                    if self.save_retry.is_none() {
                        self.add_log(&format!("settings.json: {err}"));
                        self.show_logs_drawer = true;
                    }
                    self.save_retry = Some(Instant::now() + Duration::from_secs(10));
                }
            }
        } else {
            self.save_retry = None;
        }
    }

    fn reap_exited_games(&mut self) {
        if self.running_processes.is_empty() {
            return;
        }
        let active_pid = self.running_processes.get(self.current_ipc_index).map(|rp| rp.child.id());
        let mut exited = Vec::new();
        self.running_processes.retain_mut(|rp| {
            if let Ok(Some(status)) = rp.child.try_wait() {
                exited.push(format!("{} — {status}", rp.game.name));
                return false;
            }
            true
        });
        if exited.is_empty() {
            return;
        }
        for line in exited {
            self.add_log(&line);
        }
        if self.running_processes.is_empty() {
            self.stop_farming();
        } else if let Some(idx) = self.running_processes.iter().position(|rp| Some(rp.child.id()) == active_pid) {
            self.current_ipc_index = idx;
        } else {
            self.current_ipc_index = 0;
            let rp = &self.running_processes[0];
            self.discord_ipc.set_activity(&rp.game.app_id, &rp.game.name, "In Game", Some(rp.child.id()));
        }
    }

    fn update_ui(&mut self, ctx: &egui::Context) {
        // Обработка закрытия окна (сворачивание в трей при клике на крестик)
        if ctx.input(|i| i.viewport().close_requested())
            && self.minimize_to_tray && self.tray_manager.is_some() && !self.is_quitting
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_to_tray(ctx);
        }

        self.protect_input(ctx.input(|i| i.focused && i.viewport().minimized != Some(true)), Instant::now());
        self.poll_runtime(ctx);
        if self.is_quitting {
            return;
        }
        if std::mem::take(&mut self.timer_attention_pending) {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }

        self.render_artcraft_ui(ctx);
        self.protect_input(ctx.input(|i| i.focused && i.viewport().minimized != Some(true)), Instant::now());

        self.persist_settings();

        // Не запрашиваем периодическую перерисовку, когда окно скрыто в трей:
        // на Windows скрытый HWND не получает WM_PAINT, и таймер зациклит winit в ControlFlow::Poll.
        if !self.is_hidden_to_tray {
            ctx.request_repaint_after(self.options.frame_delay(self.parallax_theme.is_enabled()));
        }
    }

    fn poll_runtime(&mut self, ctx: &egui::Context) {
        self.dashboard.tick();
        self.poll_transfer();
        // Опрос событий системного трея
        if let Some(tray) = &self.tray_manager {
            let tooltip = self.tray_status();
            tray.set_tooltip(&tooltip);
        }
        while let Some(action) = self.tray_manager.as_ref().and_then(tray::TrayManager::update) {
            match action {
                tray::TrayAction::Settings | tray::TrayAction::Statistics => {
                    self.show_from_tray(ctx);
                    self.navigate(if action == tray::TrayAction::Settings {
                        AppMode::Settings
                    } else {
                        AppMode::Statistics
                    }, ctx);
                }
                tray::TrayAction::Sound => self.options.sound = !self.options.sound,
                tray::TrayAction::Show => {
                    self.show_from_tray(ctx);
                }
                tray::TrayAction::Hide => {
                    self.hide_to_tray(ctx);
                }
                tray::TrayAction::NextGame => {
                    if self.session.kind() == Some(RunKind::Random)
                        || (self.session.kind().is_none() && self.app_mode == AppMode::RandomBatch)
                    {
                        self.launch_random_batch();
                    } else {
                        let candidates: Vec<&DbGame> = self.all_games.iter()
                            .filter(|g| !self.farmed_history_names.contains(&g.name))
                            .collect();
                        let chosen = if !candidates.is_empty() {
                            let mut rng = rand::thread_rng();
                            candidates[rand::Rng::gen_range(&mut rng, 0..candidates.len())]
                        } else if !self.all_games.is_empty() {
                            let mut rng = rand::thread_rng();
                            &self.all_games[rand::Rng::gen_range(&mut rng, 0..self.all_games.len())]
                        } else {
                            continue;
                        };
                        self.launch_single_game(chosen.name.clone(), chosen.exe.clone(), chosen.id.clone());
                    }
                }
                tray::TrayAction::StopGames => {
                    self.stop_farming();
                }
                tray::TrayAction::Quit => {
                    self.is_quitting = true;
                    self.stop_all_active_games();
                    self.discord_ipc.clear_activity_and_wait(Duration::from_millis(300));
                    self.persist_settings();
                    self.tray_manager = None;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
            }
        }

        // Повторный запуск exe выводит уже открытый экземпляр вместо дубля в трее
        let show_from_second_instance = self
            .single_instance
            .as_ref()
            .is_some_and(|guard| guard.poll_show_requested());
        if show_from_second_instance {
            self.show_from_tray(ctx);
        }

        // Прием обновлений базы игр Discord (detectable API)
        if let Some(rx) = &self.detectable_sync_rx {
            match rx.try_recv() {
                Ok(db_sync::DetectableSyncEvent::Updated { remote_games, icon_meta }) => {
                    self.settings_view.catalog_online = Some(true);
                    let current = std::mem::take(&mut self.all_games);
                    let (with_custom, _) =
                        db_sync::merge_games(self.custom_games.clone(), current, clean_game_name);
                    let (merged, added_count) =
                        db_sync::merge_games(with_custom, remote_games, clean_game_name);
                    let total = merged.len();
                    self.all_games = merged;
                    self.dashboard.invalidate_catalog();
                    self.last_search_query.clear();
                    self.icon_cache.update_remote_meta(icon_meta);
                    let t = get_i18n(self.language);
                    if added_count > 0 {
                        self.add_log(
                            &t.log_db_updated
                                .replace("{1}", &added_count.to_string())
                                .replace("{2}", &total.to_string()),
                        );
                    } else {
                        self.add_log(&t.log_db_uptodate.replace("{1}", &total.to_string()));
                    }
                    self.detectable_sync_rx = None;
                }
                Ok(db_sync::DetectableSyncEvent::Failed(err)) => {
                    self.catalog_failed();
                    self.add_log(&err);
                    self.detectable_sync_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.detectable_sync_rx = None;
                }
            }
        }

        // Прием событий вкладки квестов и фоновой проверки токена
        while let Ok(ev) = self.quests_event_rx.try_recv().or_else(|_| self.worker.event_rx.try_recv()) {
            match ev {
                quest_api::QuestsSyncEvent::TokenDiscovered(tok) => {
                    self.sync_discovered_token(tok);
                }
                quest_api::QuestsSyncEvent::Loaded { token, quests } => {
                    self.quests_loading = false;
                    if let Some(tok) = token {
                        self.sync_discovered_token(tok);
                    }
                    match quests {
                        Ok(items) => {
                            let video_total = items.iter().filter(|q| q.has_video()).count();
                            let pending_total = items.iter().filter(|q| !q.completed).count();
                            let pending_video = items
                                .iter()
                                .filter(|q| !q.completed && q.has_video())
                                .count();
                            for q in &items {
                                if !q.app_id.is_empty() {
                                    self.icon_cache.ensure_requested(&q.app_id);
                                }
                            }
                            self.quests_list = items;
                            self.quests_error = None;
                            self.add_log(&format!(
                                "Discord quests: {} (pending: {}, video: {}/{})",
                                self.quests_list.len(),
                                pending_total,
                                pending_video,
                                video_total
                            ));
                        }
                        Err(err) => {
                            self.quests_error = Some(err);
                        }
                    }
                }
                quest_api::QuestsSyncEvent::Enrolled {
                    quest_id,
                    enrolled_at_unix,
                    result,
                } => {
                    if self.quests_enrolling_id.as_deref() == Some(&quest_id) {
                        self.quests_enrolling_id = None;
                    }
                    match result {
                        Ok(()) => {
                            let mut q_name = quest_id.clone();
                            for q in &mut self.quests_list {
                                if q.quest_id == quest_id {
                                    q.enrolled = true;
                                    q.enrolled_at_unix = Some(enrolled_at_unix);
                                    q_name = q.quest_name.clone();
                                    break;
                                }
                            }
                            let t = get_i18n(self.language);
                            self.add_log(&t.log_quest_enrolled.replace("{1}", &q_name));
                        }
                        Err(e) => {
                            self.add_log(&format!("Quest enroll error: {}", e));
                        }
                    }
                }
                quest_api::QuestsSyncEvent::VideoFinished(result) => {
                    // A successful progress event normally stops the run first.
                    self.stop_farming();
                    let t = get_i18n(self.language);
                    match result {
                        Err(reason) => self.add_log(&format!("{}: {}", t.log_video_failed, reason)),
                        Ok(true) => self.add_log(t.log_quest_completed_stopped),
                        Ok(false) => {}
                    }
                }
                quest_api::QuestsSyncEvent::ProgressUpdated {
                    quest_id,
                    task_kind,
                    current_seconds,
                    completed,
                } => {
                    let mut should_auto_stop = false;
                    for q in &mut self.quests_list {
                        if q.quest_id == quest_id {
                            if task_kind == quest_api::QuestTaskKind::WatchVideo {
                                if let Some(ref mut vt) = q.video_task {
                                    vt.current_seconds = current_seconds;
                                }
                            } else if task_kind == quest_api::QuestTaskKind::AchievementActivity {
                                if let Some(ref mut at) = q.achievement_task {
                                    at.current_seconds = current_seconds;
                                }
                            } else if let Some(ref mut pt) = q.play_task {
                                pt.current_seconds = current_seconds;
                            }
                            q.completed = completed;
                            if completed && self.session.kind() == Some(RunKind::Single) {
                                let matches_active = self.active_quest_id.as_deref() == Some(&quest_id)
                                    || (!q.app_id.is_empty()
                                        && self.running_processes.iter().any(|rp| rp.game.app_id == q.app_id));
                                if matches_active {
                                    should_auto_stop = true;
                                }
                            }
                            break;
                        }
                    }
                    if should_auto_stop {
                        self.stop_farming();
                        let t = get_i18n(self.language);
                        self.add_log(t.log_quest_completed_stopped);
                    }
                }
                quest_api::QuestsSyncEvent::ActiveQuestChanged {
                    quest_id,
                    active_label,
                } => {
                    if self.session.kind() == Some(RunKind::Queue) {
                        self.active_quest_id = quest_id;
                        self.active_quest_exe_label = active_label;
                    }
                }
                quest_api::QuestsSyncEvent::AllQuestsFinished {
                    completed_quests,
                    skipped_quests,
                    stopped_early,
                } => {
                    if self.session.kind() == Some(RunKind::Queue) {
                        self.stop_all_active_games();
                        self.discord_ipc.clear_activity();
                        let t = get_i18n(self.language);
                        if !skipped_quests.is_empty() {
                            self.add_log(
                                &t.log_all_quests_skipped
                                    .replace("{1}", &skipped_quests.len().to_string()),
                            );
                        }
                        if !stopped_early {
                            if !completed_quests.is_empty() {
                                self.add_log(t.log_all_quests_done);
                            }
                            self.notify(Alert::Queue);
                            if !completed_quests.is_empty() || !skipped_quests.is_empty() {
                                self.quest_rewards_banner = Some(QuestRewardsSummary {
                                    completed_quests,
                                    skipped_quests,
                                });
                            }
                        }
                    }
                }
                quest_api::QuestsSyncEvent::DurationHint { needed_minutes } => {
                    if self.session.kind().is_some() && self.interval_minutes < needed_minutes {
                        self.interval_minutes = needed_minutes;
                        let t = get_i18n(self.language);
                        self.add_log(
                            &t.log_timer_extended.replace("{1}", &needed_minutes.to_string()),
                        );
                    }
                }
            }
        }

        // Прием логов из фонового Heartbeat API воркера квестов
        while let Ok(msg) = self.worker.log_rx.try_recv() {
            self.active_quest_status = Some(msg.clone());
            self.add_log(&msg);
        }

        // Опрос результата проверки или автопоиска токена в настройках
        if let Some(rx) = &self.token_action_rx {
            match rx.try_recv() {
                Ok(quest_api::TokenActionEvent::Verified { token, result }) => {
                    self.token_action_rx = None;
                    let t = get_i18n(self.language);
                    match result {
                        Ok(_account_label) => {
                            if self.operating_mode.allow_api() || self.pending_phoenix_activate {
                                self.apply_token(Some(token.clone()));
                                self.token_input = token;
                                let msg = t.token_valid_saved.to_owned();
                                self.token_status = Some((true, msg.clone()));
                                self.add_log(&msg);
                                if self.pending_phoenix_activate {
                                    self.pending_phoenix_activate = false;
                                    self.phoenix_verified_ready = true;
                                    self.set_operating_mode(OperatingMode::PhoenixAdvanced, ctx);
                                } else if self.operating_mode.allow_api() && !self.quests_loading {
                                    self.start_quests_sync(ctx.clone());
                                }
                            }
                        }
                        Err(_) => {
                            self.pending_phoenix_activate = false;
                            self.phoenix_verified_ready = false;
                            let msg = t.token_invalid_err.to_owned();
                            self.token_status = Some((false, msg.clone()));
                            self.add_log(&msg);
                        }
                    }
                }
                Ok(quest_api::TokenActionEvent::AutoDetected(found)) => {
                    self.token_action_rx = None;
                    if self.operating_mode.allow_api() {
                        let t = get_i18n(self.language);
                        if let Some((token, _account_label)) = found {
                            self.apply_token(Some(token.clone()));
                            self.token_input = token;
                            let msg = t.token_autodetected_msg.to_owned();
                            self.token_status = Some((true, msg.clone()));
                            self.add_log(&msg);
                            if !self.quests_loading {
                                self.start_quests_sync(ctx.clone());
                            }
                        } else {
                            self.token_status = Some((false, t.token_not_found_in_discord.to_string()));
                            self.add_log(t.token_not_found_in_discord);
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.token_action_rx = None;
                }
            }
        }

        // Опрос статуса автообновления
        let was_available = matches!(self.updater.status, updater::UpdateStatus::Available { .. });
        let update_outcome = self.updater.poll();
        if !was_available && matches!(self.updater.status, updater::UpdateStatus::Available { .. }) {
            self.notify(Alert::Update);
        }
        if let Some(log_msg) = update_outcome.log {
            self.add_log(&log_msg);
        }
        if update_outcome.restart_ready {
            self.is_quitting = true;
            self.stop_all_active_games();
            self.discord_ipc.clear_activity_and_wait(Duration::from_millis(300));
            self.persist_settings();
            self.tray_manager = None;
            self.single_instance = None;
            std::process::exit(0);
        }

        self.reap_exited_games();
        // Таймер активности
        if self.session.kind().is_some() {
            if let Some(kind) = self.session.expired(Instant::now(), self.interval_minutes) {
                self.handle_timer_finished(kind);
            }

            // Динамическая ротация Discord IPC внутри пачки каждые 2 минуты
            if self.session.kind() == Some(RunKind::Random) && !self.running_processes.is_empty() {
                if self.last_ipc_rotation.elapsed() >= Duration::from_secs(120) {
                    self.last_ipc_rotation = Instant::now();
                    self.current_ipc_index = (self.current_ipc_index + 1) % self.running_processes.len();
                    let rp = &self.running_processes[self.current_ipc_index];
                    if !rp.game.app_id.is_empty() {
                        let pid = rp.child.id();
                        self.discord_ipc.set_activity(&rp.game.app_id, &rp.game.name, "In Game", Some(pid));
                        let t = get_i18n(self.language);
                        self.add_log(
                            &t.log_ipc_switched
                                .replace("{1}", &rp.game.name)
                                .replace("{2}", &pid.to_string()),
                        );
                    }
                }
            } else if self.session.kind() != Some(RunKind::Random) && !self.running_processes.is_empty()
                && self.last_ipc_keepalive.elapsed() >= Duration::from_secs(15)
            {
                self.last_ipc_keepalive = Instant::now();
                if let Some(rp) = self.running_processes.first() {
                    if !rp.game.app_id.is_empty() {
                        self.discord_ipc.ensure_activity(
                            &rp.game.app_id,
                            &rp.game.name,
                            "In Game",
                            Some(rp.child.id()),
                        );
                    }
                }
            }
        }

        // Периодически отслеживаем активный клиент Discord (Electron / Phoenix) и RPC pipe
        if self.last_discord_status_refresh.elapsed() >= Duration::from_secs(2) {
            let new_client = anti_pause::detect_discord_client_status();
            let new_ipc = self.discord_ipc.status();
            if new_client.running_kind != self.discord_client_status.running_kind
                || new_client.running_exe_path != self.discord_client_status.running_exe_path
            {
                let t = get_i18n(self.language);
                self.add_log(&format!(
                    "{} {}",
                    t.discord_client_label,
                    new_client.format_summary(t.discord_client_not_found)
                ));
                self.anti_pause_active = anti_pause::is_anti_pause_installed();
            }
            self.discord_client_status = new_client;
            if self.ipc_status.connected && !new_ipc.connected && self.session.kind().is_some() {
                self.notify(Alert::Connection);
            }
            self.ipc_status = new_ipc;
            self.last_discord_status_refresh = Instant::now();
        }

        // Прием публичного поиска игры по App ID (/applications/{id}/rpc)
        if let Some(rx) = &self.add_game_lookup_rx {
            match rx.try_recv() {
                Ok(Ok(info)) => {
                    if let Some(name) = info.name {
                        self.add_game_name = name;
                    }
                    if let Some(hash) = info.icon_hash {
                        let clean_id = self.add_game_id.trim().to_string();
                        if !clean_id.is_empty() {
                            let mut map = std::collections::HashMap::new();
                            map.insert(
                                clean_id.clone(),
                                icon_cache::AppIconMeta {
                                    public_title: None,
                                    icon_hash: Some(hash),
                                    cover_image_hash: None,
                                    steam_id: None,
                                },
                            );
                            self.icon_cache.update_remote_meta(map);
                            self.icon_cache.ensure_requested(&clean_id);
                        }
                    }
                    self.add_game_status = Some((true, "Данные игры получены из Discord".to_string()));
                    self.add_game_lookup_rx = None;
                }
                Ok(Err(err)) => {
                    self.add_game_status = Some((false, err));
                    self.add_game_lookup_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.add_game_lookup_rx = None;
                }
            }
        }
    }
}

// Hidden windows do not reliably receive WM_PAINT. Keep one owner of the
// runtime state at a time, without rendering or forcing the window visible.
struct DesktopApp {
    state: Arc<std::sync::Mutex<GameFarmerApp>>,
    shutdown: Arc<AtomicBool>,
    ticker: Option<std::thread::JoinHandle<()>>,
}

impl DesktopApp {
    fn new(app: GameFarmerApp, ctx: egui::Context) -> std::io::Result<Self> {
        let state = Arc::new(std::sync::Mutex::new(app));
        let shutdown = Arc::new(AtomicBool::new(false));
        let stop = shutdown.clone();
        let shared = state.clone();
        let ticker = std::thread::Builder::new().name("tray-timer".into()).spawn(move || {
            while !stop.load(Ordering::Acquire) {
                std::thread::park_timeout(Duration::from_millis(250));
                if let Ok(mut app) = shared.try_lock() {
                    if !app.is_quitting && app.is_hidden_to_tray {
                        app.poll_runtime(&ctx);
                        app.persist_settings();
                    }
                }
            }
        })?;
        Ok(Self { state, shutdown, ticker: Some(ticker) })
    }
}

impl Drop for DesktopApp {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        if let Some(handle) = self.ticker.take() {
            handle.thread().unpark();
            let _ = handle.join();
        }
    }
}

impl eframe::App for DesktopApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.state.lock().unwrap().update_ui(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let mut app = self.state.lock().unwrap();
        app.is_quitting = true;
        app.stop_all_active_games();
        app.discord_ipc.clear_activity();
        app.persist_settings();
        app.tray_manager = None;
    }
}

fn build_custom_font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();

    // Порядок: основной UI-шрифт, затем Windows Emoji (включая U+FE0F для составных эмодзи) и Symbol.
    let system_fonts: [(&str, &str, bool); 3] = [
        ("segoe_ui", r"C:\Windows\Fonts\segoeui.ttf", false),
        ("segoe_emj", r"C:\Windows\Fonts\seguiemj.ttf", true),
        ("segoe_sym", r"C:\Windows\Fonts\seguisym.ttf", true),
    ];

    let mut prop_idx = 0;
    let mut mono_idx = fonts
        .families
        .get(&egui::FontFamily::Monospace)
        .map_or(0, |list| usize::from(!list.is_empty()));

    for (name, path, add_to_monospace) in system_fonts {
        if let Ok(data) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_owned(), egui::FontData::from_owned(data));

            let proportional = fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default();
            proportional.insert(prop_idx.min(proportional.len()), name.to_owned());
            prop_idx += 1;

            if add_to_monospace {
                let monospace = fonts
                    .families
                    .entry(egui::FontFamily::Monospace)
                    .or_default();
                monospace.insert(mono_idx.min(monospace.len()), name.to_owned());
                mono_idx += 1;
            }
        }
    }

    fonts
}

fn setup_custom_fonts(ctx: &egui::Context) {
    ctx.set_fonts(build_custom_font_definitions());
}

fn main() -> eframe::Result<()> {
    if updater::handle_legacy_temp_updater_bootstrap(EMBEDDED_DUMMY_GAME) {
        return Ok(());
    }
    let Some(instance_guard) = SingleInstanceGuard::acquire_or_signal_existing() else {
        return Ok(());
    };
    let autostart = std::env::args().any(|a| a == "--autostart");
    let icon_data = egui::IconData {
        rgba: ICON_RGBA.to_vec(),
        width: 64,
        height: 64,
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_inner_size([1160.0, 800.0])
            .with_min_inner_size([620.0, 480.0])
            .with_title("Discord Game Activity Manager")
            .with_icon(icon_data)
            .with_resizable(true),
        ..Default::default()
    };

    let mut instance_guard = Some(instance_guard);
    eframe::run_native(
        "Discord Game Activity Manager",
        options,
        Box::new(move |cc| {
            setup_custom_fonts(&cc.egui_ctx);
            theme::apply_artcraft_visuals(&cc.egui_ctx);
            #[cfg(windows)]
            let main_hwnd = {
                use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                cc.window_handle()
                    .ok()
                    .and_then(|h| match h.as_raw() {
                        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get()),
                        _ => None,
                    })
                    .unwrap_or(0)
            };
            #[cfg(not(windows))]
            let main_hwnd = 0isize;

            let mut app = GameFarmerApp::default();
            if let Some(mut guard) = instance_guard.take() {
                guard.start_watcher(main_hwnd, cc.egui_ctx.clone());
                app.single_instance = Some(guard);
            }
            app.init_tray(cc.egui_ctx.clone(), main_hwnd);
            app.start_detectable_sync(cc.egui_ctx.clone());
            if app.operating_mode.allow_api() {
                app.start_quests_sync(cc.egui_ctx.clone());
            }
            let startup = app.options.startup(autostart, app.tray_manager.is_some());
            if startup.rotate {
                app.app_mode = AppMode::RandomBatch;
                app.launch_random_batch();
            }
            if startup.hide {
                app.hide_to_tray(&cc.egui_ctx);
            }
            Ok(Box::new(DesktopApp::new(app, cc.egui_ctx.clone())?))
        }),
    )
}

impl GameFarmerApp {
    pub(crate) fn ensure_phoenix_guide_texture(
        &mut self,
        ctx: &egui::Context,
        idx: usize,
    ) -> Option<&egui::TextureHandle> {
        let slot = self.phoenix_guide_textures.get_mut(idx)?;
        if slot.is_none() {
            let bytes = PHOENIX_GUIDE_SLIDES.get(idx)?;
            if let Ok(img) = image::load_from_memory(bytes) {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                *slot = Some(ctx.load_texture(
                    format!("phoenix_guide_slide_{}", idx),
                    color_img,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
        slot.as_ref()
    }

    fn reset_account_requests(&mut self) {
        if self.session.kind() == Some(RunKind::Queue) || self.active_quest_id.is_some() {
            self.stop_farming();
        } else {
            // Ordinary local games can continue without the optional account worker.
            self.cancel_quest_worker();
        }
        self.account_cancel.store(true, Ordering::Release);
        self.account_cancel = Arc::new(AtomicBool::new(false));
        (self.quests_event_tx, self.quests_event_rx) = std::sync::mpsc::channel();
        self.quests_enrolling_id = None;
        self.quest_rewards_banner = None;
        self.timer_attention_pending = false;
        self.quests_list.clear();
        self.quests_error = None;
        self.quests_loading = false;
    }

    pub(crate) fn clear_token_state(&mut self) {
        self.reset_account_requests();
        self.discord_token = None;
        self.stored_encrypted_token = None;
        self.token_input.clear();
        self.mask_private();
        self.settings_view.confirm_forget = false;
        self.token_status = None;
        self.token_action_rx = None;
        self.pending_phoenix_activate = false;
        self.phoenix_verified_ready = false;
    }

    pub(crate) fn set_operating_mode(&mut self, mode: OperatingMode, ctx: &egui::Context) {
        if self.operating_mode != mode && self.operating_mode.allow_api() && mode.allow_api() {
            self.reset_account_requests();
        }
        self.operating_mode = mode;
        if !mode.allow_api() {
            self.clear_token_state();
        }
        if !mode.quests_tab_visible() {
            if self.app_mode == AppMode::Quests {
                self.app_mode = AppMode::SingleGame;
            }
            if self.prev_mode == AppMode::Quests {
                self.prev_mode = AppMode::SingleGame;
            }
        } else if self.quests_list.is_empty() && !self.quests_loading {
            self.start_quests_sync(ctx.clone());
        }
    }

    pub(crate) fn apply_token(&mut self, token: Option<String>) {
        let normalized = token
            .as_deref()
            .map(quest_api::normalize_token_input)
            .filter(|s| !s.is_empty());
        if self.discord_token != normalized {
            self.reset_account_requests();
        }
        self.store_account_token(normalized);
    }

    fn store_account_token(&mut self, normalized: Option<String>) {
        self.mask_private();
        self.stored_encrypted_token = normalized
            .as_deref()
            .filter(|_| self.remember_token)
            .and_then(quest_api::encrypt_token_for_storage);
        self.discord_token = normalized;
        if self.discord_token.is_some() { self.settings_view.forgotten = false; }
    }

    fn sync_discovered_token(&mut self, token: String) {
        if !self.operating_mode.allow_api() || self.discord_token.is_some() {
            return;
        }
        let normalized = quest_api::normalize_token_input(&token);
        if normalized.is_empty() {
            return;
        }
        if self.token_input.trim().is_empty() {
            self.token_input = normalized.clone();
        }
        self.store_account_token(Some(normalized));
    }
}

#[cfg(test)]
mod session_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_deserialize_without_discord_token_field() {
        let legacy_json = r#"{
            "language": "Ru",
            "ui_scale": "Normal",
            "interval_minutes": 15,
            "batch_size": 8
        }"#;
        let parsed: AppSettings = serde_json::from_str(legacy_json).expect("deserialize legacy settings");
        assert_eq!(parsed.discord_token, None);
    }

    #[test]
    fn operating_mode_capabilities_and_legacy_migration() {
        assert!(!OperatingMode::PhoenixNoQuests.quests_tab_visible());
        assert!(!OperatingMode::PhoenixNoQuests.allow_api());
        assert!(!OperatingMode::PhoenixNoQuests.allow_local_token_extract());

        assert!(OperatingMode::ClassicElectron.quests_tab_visible());
        assert!(OperatingMode::ClassicElectron.allow_api());
        assert!(OperatingMode::ClassicElectron.allow_local_token_extract());

        assert!(OperatingMode::PhoenixAdvanced.quests_tab_visible());
        assert!(OperatingMode::PhoenixAdvanced.allow_api());
        assert!(!OperatingMode::PhoenixAdvanced.allow_local_token_extract());

        let legacy_classic: AppSettings =
            serde_json::from_str(r#"{"safe_no_api_mode": false}"#).expect("legacy classic");
        assert_eq!(legacy_classic.resolved_operating_mode(), OperatingMode::ClassicElectron);

        let legacy_safe: AppSettings =
            serde_json::from_str(r#"{"safe_no_api_mode": true}"#).expect("legacy safe");
        assert_eq!(legacy_safe.resolved_operating_mode(), OperatingMode::PhoenixNoQuests);

        let explicit_adv: AppSettings = serde_json::from_str(
            r#"{"safe_no_api_mode": false, "operating_mode": "PhoenixAdvanced"}"#,
        )
        .expect("explicit phoenix advanced");
        assert_eq!(explicit_adv.resolved_operating_mode(), OperatingMode::PhoenixAdvanced);
    }

    #[test]
    fn settings_roundtrip_with_discord_token() {
        let cfg = AppSettings {
            discord_token: Some("test.token.value".to_string()),
            ..AppSettings::default()
        };
        let json = serde_json::to_string(&cfg).expect("serialize settings");
        let parsed: AppSettings = serde_json::from_str(&json).expect("deserialize settings");
        assert_eq!(parsed.discord_token.as_deref(), Some("test.token.value"));
    }

    #[test]
    fn sync_stub_file_refreshes_same_size_stale_stub() {
        let dir = std::env::temp_dir().join(format!("dgf_stub_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let dummy = dir.join("dummy_game.exe");
        let stub = dir.join("sub/hero_siege.exe");
        std::fs::write(&dummy, b"NEW_STUB_DATA_V2").unwrap();
        std::fs::create_dir_all(stub.parent().unwrap()).unwrap();
        std::fs::write(&stub, b"OLD_STUB_DATA_V1").unwrap();

        // Same 16-byte length, different bytes: must overwrite
        assert!(GameFarmerApp::sync_stub_file(&dummy, &stub));
        assert_eq!(std::fs::read(&stub).unwrap(), b"NEW_STUB_DATA_V2");

        // Identical content: no redundant copy
        assert!(!GameFarmerApp::sync_stub_file(&dummy, &stub));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detectable_win_exe_filter() {
        assert!(GameFarmerApp::is_detectable_win_exe("hero_siege.exe"));
        assert!(GameFarmerApp::is_detectable_win_exe("bin/x64/cyberpunk2077.exe"));
        assert!(!GameFarmerApp::is_detectable_win_exe(""));
        assert!(!GameFarmerApp::is_detectable_win_exe("game.app/Contents/MacOS/game"));
        assert!(GameFarmerApp::is_detectable_win_exe("gta6.exe"));
        assert!(GameFarmerApp::is_detectable_win_exe("petitplanet.exe"));
    }

    #[test]
    fn petit_planet_queries_matching() {
        assert!(game_matches_query("Petit Planet", "petitplanet.exe", "пет пленет"));
        assert!(game_matches_query("Petit Planet", "petitplanet.exe", "пет планет"));
        assert!(game_matches_query("Petit Planet", "petitplanet.exe", "петит пленет"));
        assert!(game_matches_query("Petit Planet", "petitplanet.exe", "петит планет"));
        assert!(game_matches_query("Petit Planet", "petitplanet.exe", "petit planet"));
        assert!(game_matches_query("Petit Planet", "petitplanet.exe", "petitplanet"));
        assert!(game_matches_query("Petit Planet", "petitplanet.exe", "гача"));
        assert!(game_matches_query("Petit Planet", "petitplanet.exe", "аниме"));
        assert!(!game_matches_query("Genshin Impact", "genshinimpact.exe", "пет пленет"));
    }

    #[test]
    fn gta_queries_matching() {
        assert!(game_matches_query("Grand Theft Auto VI", "gta6.exe", "гта 6"));
        assert!(game_matches_query("Grand Theft Auto VI", "gta6.exe", "гта6"));
        assert!(game_matches_query("Grand Theft Auto VI", "gta6.exe", "gta 6"));
        assert!(game_matches_query("Grand Theft Auto VI", "gta6.exe", "gta6"));
        assert!(game_matches_query("Grand Theft Auto VI", "gta6.exe", "gta vi"));
        assert!(!game_matches_query("Grand Theft Auto V Legacy", "gta5.exe", "гта 6"));
        assert!(!game_matches_query("Grand Theft Auto V Legacy", "gta5.exe", "gta 6"));
        assert!(game_matches_query("Grand Theft Auto V Legacy", "gta5.exe", "гта 5"));
        assert!(game_matches_query("Grand Theft Auto VI", "gta6.exe", "гта"));
        assert!(game_matches_query("Grand Theft Auto VI", "gta6.exe", "gta"));
    }

    #[test]
    fn autostart_command_quotes_path_and_flag() {
        let p = Path::new(r"C:\Users\Test User\AppData\Local\Programs\DiscordGameFarmer\discord-game-farmer.exe");
        assert_eq!(
            format_autostart_command(p),
            "\"C:\\Users\\Test User\\AppData\\Local\\Programs\\DiscordGameFarmer\\discord-game-farmer.exe\" --autostart"
        );
    }

    #[test]
    fn custom_fonts_support_all_ui_emojis() {
        let fonts = egui::epaint::text::Fonts::new(1.0, 2048, build_custom_font_definitions());
        let mut lock = fonts.lock();
        let samples = [
            "🎮", "🎯", "✨", "⚠️", "⏹", "★", "☆", "●", "○", "💥", "⚡", "📦", "🎨",
            "↻", "☰", "⊞", "❐", "□", "✕", "⚙", "▲", "▼", "↗", "←", "→", "■", "—",
        ];
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            let font_id = egui::FontId::new(14.0, family.clone());
            for sample in samples {
                assert!(
                    lock.fonts.has_glyphs(&font_id, sample),
                    "Шрифт {:?} не поддерживает символ {:?}",
                    family,
                    sample
                );
            }
        }
    }
}
