use super::*;
use chrono::Timelike;
use std::sync::mpsc::{channel, Receiver};
mod panel;
mod transfer;
pub(crate) use panel::Page;

pub(crate) fn tr(lang: Language, words: [&'static str; 3]) -> &'static str {
    words[match lang {
        Language::Ru => 0,
        Language::Uk => 1,
        Language::En => 2,
    }]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Options {
    pub sidebar_expanded: Option<bool>,
    pub start_hidden: bool,
    pub start_games: bool,
    pub view_mode: GameViewMode,
    pub sort_mode: GameSortMode,
    pub economy: bool,
    pub fps: u16,
    pub streamer: bool,
    alerts: [bool; 4],
    pub sound: bool,
    accent: u8,
    opacity: u8,
    volume: u8,
    quiet: bool,
    from: u8,
    until: u8,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            sidebar_expanded: None,
            start_hidden: true,
            start_games: false,
            view_mode: GameViewMode::Grid,
            sort_mode: GameSortMode::NameAsc,
            economy: false,
            fps: 60,
            streamer: false,
            alerts: [true; 4],
            sound: false,
            accent: 0,
            opacity: 88,
            volume: 35,
            quiet: false,
            from: 22,
            until: 8,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Alert {
    Timer,
    Queue,
    Connection,
    Update,
}
pub(crate) struct Startup {
    pub hide: bool,
    pub rotate: bool,
}
impl Options {
    pub(crate) fn startup(self, sign_in: bool, tray_available: bool) -> Startup {
        Startup {
            hide: sign_in && tray_available && self.start_hidden,
            rotate: sign_in && self.start_games,
        }
    }
    pub(crate) fn accent_color(self) -> egui::Color32 {
        match self.accent {
            1 => egui::Color32::from_rgb(122, 191, 255),
            2 => egui::Color32::from_rgb(199, 164, 255),
            3 => egui::Color32::from_rgb(255, 190, 95),
            _ => theme::ACTIVE_GREEN_TEXT,
        }
    }
    pub(crate) fn panel_color(self) -> egui::Color32 {
        egui::Color32::from_rgba_unmultiplied(
            10,
            13,
            19,
            (u16::from(self.opacity) * 255 / 100) as u8,
        )
    }
    // Cards sit on an already tinted panel. A second full-strength tint
    // would obscure the artwork even at the minimum setting.
    pub(crate) fn nested_color(self, color: egui::Color32) -> egui::Color32 {
        let strength = (self.opacity.clamp(45, 100) as f32 - 45.) / 55.;
        let alpha = (54. + 201. * strength * strength).round() as u8;
        let [r, g, b, _] = color.to_srgba_unmultiplied();
        egui::Color32::from_rgba_unmultiplied(r, g, b, alpha)
    }
    pub(crate) fn secondary_text(self) -> egui::Color32 {
        if self.opacity < 75 {
            theme::TEXT_PRIMARY
        } else {
            theme::TEXT_SECONDARY
        }
    }
    pub(crate) fn style_content(self, ui: &mut egui::Ui) {
        let v = ui.visuals_mut();
        v.panel_fill = self.panel_color();
        v.faint_bg_color = self.nested_color(egui::Color32::from_rgb(23, 28, 37));
        let input = self.nested_color(theme::BG_INPUT);
        v.extreme_bg_color = input;
        v.widgets.inactive.weak_bg_fill = input;
        v.widgets.inactive.bg_fill = input;
        if self.opacity < 75 {
            v.widgets.noninteractive.fg_stroke.color = egui::Color32::WHITE;
        }
    }

    pub fn validated(mut self) -> Self {
        self.accent = self.accent.min(3);
        self.opacity = self.opacity.clamp(45, 100);
        if ![15, 30, 60, 120].contains(&self.fps) {
            self.fps = 60;
        }
        self.volume = self.volume.min(100);
        self.from = self.from.min(23);
        self.until = self.until.min(23);
        self
    }
    pub fn frame_delay(self, animated: bool) -> Duration {
        if self.economy || !animated {
            Duration::from_millis(200)
        } else {
            Duration::from_secs_f64(1.0 / f64::from(self.fps.max(1)))
        }
    }
    fn permits(self, event: Alert, hour: u8) -> bool {
        let within = if self.from < self.until {
            (self.from..self.until).contains(&hour)
        } else {
            hour >= self.from || hour < self.until
        };
        self.alerts[event as usize] && !(self.quiet && within)
    }
}

#[derive(Default)]
pub(crate) struct SettingsView {
    pub page: Page,
    pub load_failed: bool,
    search: String,
    focus_search: bool,
    reveal_until: Option<Instant>,
    confirm_reveal: bool,
    pub confirm_forget: bool,
    pub forgotten: bool,
    pub catalog_online: Option<bool>,
    transfer: Option<Receiver<transfer::Outcome>>,
    reset_style: bool,
    pending: Option<transfer::Profile>,
    profiles: transfer::Library,
    message: Option<&'static str>,
    copied: Option<Instant>,
    last_alert: Option<(Alert, Instant)>,
    last_connection: Option<Instant>,
}

impl GameFarmerApp {
    pub(crate) fn mask_private(&mut self) {
        self.token_revealed = false;
        self.settings_view.reveal_until = None;
        self.settings_view.confirm_reveal = false;
    }
    pub(crate) fn protect_input(&mut self, focused: bool, now: Instant) {
        let editing = self.show_phoenix_token_modal
            || (self.app_mode == AppMode::Settings && self.settings_view.page == Page::Privacy);
        if !editing
            || !focused
            || self.is_hidden_to_tray
            || self.options.streamer
            || self
                .settings_view
                .reveal_until
                .is_some_and(|deadline| now >= deadline)
        {
            self.mask_private();
        }
    }
    pub(crate) fn reveal_control(&mut self, ui: &mut egui::Ui, t: &I18n) {
        if self.options.streamer {
            return;
        }
        let label = if self.token_revealed {
            t.token_hide_btn
        } else if self.settings_view.confirm_reveal {
            tr(
                self.language,
                ["Показать на 10 с", "Показати на 10 с", "Show for 10 s"],
            )
        } else {
            t.token_show_btn
        };
        if ui
            .add(theme::outline_button(label, theme::TEXT_PRIMARY).min_size(egui::vec2(100., 28.)))
            .clicked()
        {
            if self.token_revealed {
                self.mask_private();
            } else if self.settings_view.confirm_reveal {
                self.settings_view.confirm_reveal = false;
                self.token_revealed = true;
                self.settings_view.reveal_until = Some(Instant::now() + Duration::from_secs(10));
            } else {
                self.settings_view.confirm_reveal = true;
            }
        }
        if self.settings_view.confirm_reveal {
            ui.colored_label(
                theme::BADGE_AMBER_TEXT,
                tr(
                    self.language,
                    [
                        "Токен увидят все, кто видит экран.",
                        "Токен побачать усі, хто бачить екран.",
                        "Anyone viewing the screen can see the token.",
                    ],
                ),
            );
            if ui
                .button(tr(self.language, ["Отмена", "Скасувати", "Cancel"]))
                .clicked()
            {
                self.mask_private();
            }
        }
    }
    pub(crate) fn redact(&self, text: &str) -> String {
        let mut result = text.to_owned();
        for secret in [
            self.discord_token.as_deref(),
            Some(self.token_input.trim()),
            self.stored_encrypted_token.as_deref(),
        ]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        {
            result = result.replace(secret, "•••");
        }
        if result.to_ascii_lowercase().contains("authorization:") || result.contains("dpapi:") {
            return "[redacted]".into();
        }
        result
    }
    pub(crate) fn token_badge(&self, t: &I18n) -> &'static str {
        if self.save_retry.is_some() {
            return tr(
                self.language,
                ["Ошибка записи", "Помилка запису", "Save failed"],
            );
        }
        if self.discord_token.is_none() {
            return t.token_missing_badge;
        }
        if self.remember_token
            && self.stored_encrypted_token.is_some()
            && self.saved_settings.discord_token == self.stored_encrypted_token
        {
            return t.token_saved_badge;
        }
        tr(
            self.language,
            ["Только сеанс", "Лише сеанс", "Session only"],
        )
    }
    fn change_storage(&mut self, remember: bool) {
        self.remember_token = remember;
        self.stored_encrypted_token = if remember {
            self.discord_token
                .as_deref()
                .and_then(quest_api::encrypt_token_for_storage)
        } else {
            None
        };
        self.save_retry = None;
        self.persist_settings();
    }
    pub(crate) fn show_update_banner(&self) -> bool {
        (self.app_mode == AppMode::Settings && self.settings_view.page == Page::Updates)
            || self
                .options
                .permits(Alert::Update, Local::now().hour() as u8)
    }
    pub(crate) fn catalog_failed(&mut self) {
        if self.settings_view.catalog_online != Some(false) {
            self.notify(Alert::Connection);
        }
        self.settings_view.catalog_online = Some(false);
    }
    pub(crate) fn notify(&mut self, event: Alert) {
        if !self.options.permits(event, Local::now().hour() as u8) {
            return;
        }
        if event == Alert::Connection {
            if self
                .settings_view
                .last_connection
                .is_some_and(|at| at.elapsed() < Duration::from_secs(60))
            {
                return;
            }
            self.settings_view.last_connection = Some(Instant::now());
        }
        self.settings_view.last_alert = Some((event, Instant::now()));
        if event == Alert::Queue {
            self.timer_attention_pending = true;
        }
        if self.is_hidden_to_tray || !is_window_visible_and_unminimized(self.main_hwnd) {
            if let Some(tray) = &self.tray_manager {
                tray.notifier()
                    .show_balloon("Discord Game Activity Manager", event.label(self.language));
            }
        }
        if self.options.sound {
            play_tone(self.options.volume);
        }
    }
    pub(crate) fn show_alert(&mut self, ctx: &egui::Context) {
        if let Some((event, at)) = self.settings_view.last_alert {
            if at.elapsed() > Duration::from_secs(5)
                || !self.options.permits(event, Local::now().hour() as u8)
            {
                self.settings_view.last_alert = None;
                return;
            }
            egui::Area::new(egui::Id::new("settings-alert"))
                .anchor(egui::Align2::RIGHT_BOTTOM, [-14., -38.])
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(theme::BG_INPUT)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(event.label(self.language));
                                if ui.small_button("×").clicked() {
                                    self.settings_view.last_alert = None;
                                }
                            });
                        });
                });
        }
    }
}

impl Alert {
    fn label(self, lang: Language) -> &'static str {
        tr(
            lang,
            match self {
                Self::Timer => [
                    "Время сеанса истекло",
                    "Час сеансу минув",
                    "Session timer expired",
                ],
                Self::Queue => ["Очередь завершена", "Чергу завершено", "Queue finished"],
                Self::Connection => [
                    "Ошибка подключения",
                    "Помилка з’єднання",
                    "Connection error",
                ],
                Self::Update => [
                    "Доступно обновление",
                    "Доступне оновлення",
                    "Update available",
                ],
            },
        )
    }
}

#[cfg(windows)]
fn play_tone(volume: u8) {
    if volume == 0 || cfg!(test) {
        return;
    }
    std::thread::spawn(move || {
        #[link(name = "winmm")]
        extern "system" {
            fn PlaySoundW(data: *const u16, module: isize, flags: u32) -> i32;
        }
        let mut wav=b"RIFF\x64\x06\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x40\x06\0\0".to_vec();
        for i in 0..800 {
            let phase = std::f32::consts::TAU * 880. * i as f32 / 8000.;
            let amplitude = volume as f32 * 150. * (std::f32::consts::PI * i as f32 / 800.).sin();
            wav.extend_from_slice(&((phase.sin() * amplitude) as i16).to_le_bytes());
        }
        // SND_MEMORY | SND_NODEFAULT | SND_NOSTOP, synchronous on this worker.
        unsafe {
            PlaySoundW(wav.as_ptr().cast(), 0, 0x16);
        }
    });
}
#[cfg(not(windows))]
fn play_tone(_: u8) {}

#[cfg(test)]
mod tests;
