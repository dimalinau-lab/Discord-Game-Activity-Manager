use super::*;
use std::io::{self, Read, Write};

// Explicit whitelist: no account, paths, arbitrary strings, logs or startup actions.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Profile {
    version: u8,
    #[serde(default)]
    accent: u8,
    #[serde(default = "default_opacity")]
    opacity: u8,
    language: Language,
    scale: UiScale,
    theme: parallax::ParallaxTheme,
    minimize_to_tray: bool,
    exclude_running: bool,
    economy: bool,
    fps: u16,
    alerts: [bool; 4],
    sound: bool,
    volume: u8,
    quiet: bool,
    from: u8,
    until: u8,
}

impl Profile {
    pub(super) fn capture(a: &GameFarmerApp) -> Self {
        let o = a.options;
        Self {
            version: 1,
            accent: o.accent,
            opacity: o.opacity,
            language: a.language,
            scale: a.ui_scale,
            theme: a.parallax_theme,
            minimize_to_tray: a.minimize_to_tray,
            exclude_running: a.exclude_running_pc_games,
            economy: o.economy,
            fps: o.fps,
            alerts: o.alerts,
            sound: o.sound,
            volume: o.volume,
            quiet: o.quiet,
            from: o.from,
            until: o.until,
        }
    }
    pub(super) fn differences(&self, app: &GameFarmerApp) -> Vec<&'static str> {
        let old = Self::capture(app);
        let l = app.language;
        let mut out = Vec::new();
        if self.language != old.language {
            out.push(tr(l, ["Язык", "Мова", "Language"]));
        }
        if self.scale != old.scale {
            out.push(tr(l, ["Масштаб", "Масштаб", "Scale"]));
        }
        if self.theme != old.theme || self.accent != old.accent || self.opacity != old.opacity {
            out.push(tr(l, ["Оформление", "Оформлення", "Appearance"]));
        }
        if self.minimize_to_tray != old.minimize_to_tray {
            out.push(tr(
                l,
                [
                    "Сворачивание в трей",
                    "Згортання в трей",
                    "Minimize to tray",
                ],
            ));
        }
        if self.exclude_running != old.exclude_running {
            out.push(tr(
                l,
                [
                    "Защита запущенных игр",
                    "Захист запущених ігор",
                    "Running game protection",
                ],
            ));
        }
        if self.economy != old.economy || self.fps != old.fps {
            out.push(tr(
                l,
                ["Производительность", "Продуктивність", "Performance"],
            ));
        }
        if self.alerts != old.alerts || self.sound != old.sound || self.volume != old.volume {
            out.push(tr(
                l,
                [
                    "Уведомления и звук",
                    "Сповіщення та звук",
                    "Notifications and sound",
                ],
            ));
        }
        if self.quiet != old.quiet || self.from != old.from || self.until != old.until {
            out.push(tr(l, ["Тихие часы", "Тихі години", "Quiet hours"]));
        }
        out
    }
    pub(super) fn appearance_defaults(app: &GameFarmerApp) -> Self {
        let settings = AppSettings::default();
        Self {
            scale: settings.ui_scale,
            theme: settings.resolved_parallax_theme(),
            accent: settings.options.accent,
            opacity: settings.options.opacity,
            ..Self::capture(app)
        }
    }
    pub(super) fn read(path: &Path) -> io::Result<Self> {
        let mut data = Vec::new();
        let file = std::fs::File::open(path)?;
        file.take(16385).read_to_end(&mut data)?;
        if data.len() > 16384 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let p: Self = serde_json::from_slice(&data)?;
        if p.version != 1
            || p.accent > 3
            || !(45..=100).contains(&p.opacity)
            || ![15, 30, 60, 120].contains(&p.fps)
            || p.volume > 100
            || p.from > 23
            || p.until > 23
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(p)
    }
    pub(super) fn write(&self, path: &Path) -> io::Result<()> {
        let data = serde_json::to_vec_pretty(self)?;
        let mut file = std::fs::File::create_new(path)?;
        file.write_all(&data)?;
        file.sync_all()
    }
    pub(super) fn apply(self, a: &mut GameFarmerApp) {
        a.language = self.language;
        if let Some(tray) = &a.tray_manager {
            tray.set_language(a.language);
        }
        a.ui_scale = self.scale;
        a.parallax_theme = self.theme;
        a.exclude_running_pc_games = self.exclude_running;
        a.minimize_to_tray = self.minimize_to_tray;
        a.options = Options {
            accent: self.accent,
            opacity: self.opacity,
            economy: self.economy,
            fps: self.fps,
            alerts: self.alerts,
            sound: self.sound,
            volume: self.volume,
            quiet: self.quiet,
            from: self.from,
            until: self.until,
            ..a.options
        };
    }
}

pub(super) enum Outcome {
    Cancelled,
    Exported,
    Read(Profile),
    Failure,
    Exists,
}

#[cfg(windows)]
fn choose(save: bool) -> io::Result<Option<PathBuf>> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut buf = vec![0u16; 32768];
    if save {
        for (b, c) in buf.iter_mut().zip("DGF-preferences.json".encode_utf16()) {
            *b = c;
        }
    }
    let filter: Vec<_> = "JSON (*.json)\0*.json\0\0".encode_utf16().collect();
    let ext: Vec<_> = "json\0".encode_utf16().collect();
    let mut dlg = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: filter.as_ptr(),
        lpstrDefExt: ext.as_ptr(),
        lpstrFile: buf.as_mut_ptr(),
        nMaxFile: buf.len() as u32,
        Flags: OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | OFN_DONTADDTORECENT
            | if save { 0 } else { OFN_FILEMUSTEXIST },
        ..unsafe { std::mem::zeroed() }
    };
    // The buffers above live for the duration of the synchronous native dialog.
    let ok = unsafe {
        if save {
            GetSaveFileNameW(&mut dlg)
        } else {
            GetOpenFileNameW(&mut dlg)
        }
    };
    if ok == 0 {
        return if unsafe { CommDlgExtendedError() } == 0 {
            Ok(None)
        } else {
            Err(io::Error::other("dialog"))
        };
    }
    let end = buf.iter().position(|n| *n == 0).unwrap_or(buf.len());
    Ok(Some(std::ffi::OsString::from_wide(&buf[..end]).into()))
}

#[cfg(not(windows))]
fn choose(_: bool) -> io::Result<Option<PathBuf>> {
    Err(io::ErrorKind::Unsupported.into())
}

impl GameFarmerApp {
    pub(super) fn begin_transfer(&mut self, save: bool, ctx: egui::Context) {
        if self.settings_view.transfer.is_some() {
            return;
        }
        let export = save.then(|| Profile::capture(self));
        let (tx, rx) = channel();
        self.settings_view.message = None;
        self.settings_view.transfer = Some(rx);
        std::thread::spawn(move || {
            let result = match choose(save) {
                Ok(Some(path)) => {
                    let name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase();
                    if !name.ends_with(".json")
                        || name == "settings.json"
                        || name.starts_with("settings.corrupt-")
                    {
                        Outcome::Failure
                    } else if let Some(profile) = export {
                        match profile.write(&path) {
                            Ok(()) => Outcome::Exported,
                            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Outcome::Exists,
                            _ => Outcome::Failure,
                        }
                    } else {
                        Profile::read(&path).map_or(Outcome::Failure, Outcome::Read)
                    }
                }
                Ok(None) => Outcome::Cancelled,
                Err(_) => Outcome::Failure,
            };
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    pub(crate) fn poll_transfer(&mut self) {
        let Some(rx) = &self.settings_view.transfer else {
            return;
        };
        let outcome = match rx.try_recv() {
            Ok(o) => o,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => Outcome::Failure,
        };
        self.settings_view.transfer = None;
        self.settings_view.message = match outcome {
            Outcome::Read(p) => {
                self.settings_view.pending = Some(p);
                None
            }
            Outcome::Cancelled => None,
            Outcome::Exported => Some(tr(
                self.language,
                ["Файл сохранён", "Файл збережено", "File saved"],
            )),
            Outcome::Exists => Some(tr(
                self.language,
                [
                    "Выберите новое имя файла",
                    "Виберіть нове ім’я файлу",
                    "Choose a new filename",
                ],
            )),
            Outcome::Failure => Some(tr(
                self.language,
                [
                    "Проверьте файл профиля и доступ к папке.",
                    "Перевірте файл профілю й доступ до папки.",
                    "Check the profile file and folder permissions.",
                ],
            )),
        };
    }
}

fn default_opacity() -> u8 {
    Options::default().opacity
}

#[derive(Default)]
pub(super) struct Library {
    dir: Option<PathBuf>,
    slots: [Option<Profile>; 3],
    backup: Option<Profile>,
    previous: Option<Profile>,
    pub(super) confirm: Option<usize>,
    invalid: [bool; 5],
    write_error: bool,
}

impl Library {
    pub(super) fn load(dir: PathBuf) -> Self {
        let mut invalid = [false; 5];
        let mut read = |idx: usize, name: String| {
            let file = dir.join(name);
            match Profile::read(&file) {
                Ok(p) => Some(p),
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(_) => {
                    invalid[idx] = true;
                    None
                }
            }
        };
        let slots = std::array::from_fn(|i| read(i, format!("profile-{}.json", i + 1)));
        let backup = read(3, "preferences-backup.json".into());
        let previous = read(4, "preferences-previous.json".into());
        Self {
            dir: Some(dir),
            slots,
            backup,
            previous,
            invalid,
            write_error: false,
            confirm: None,
        }
    }
    fn check_destination(path: &Path, expected: Option<&Profile>) -> io::Result<()> {
        match Profile::read(path) {
            Ok(p) if expected == Some(&p) => Ok(()),
            Err(e) if expected.is_none() && e.kind() == io::ErrorKind::NotFound => Ok(()),
            _ => Err(io::Error::other("Profile unavailable or changed")),
        }
    }
    pub(super) fn store(&mut self, slot: usize, p: Profile) -> io::Result<()> {
        let Some(dir) = &self.dir else { return Ok(()) };
        let bytes = serde_json::to_vec_pretty(&p)?;
        if slot < 3 {
            let path = dir.join(format!("profile-{}.json", slot + 1));
            Self::check_destination(&path, self.slots[slot].as_ref())?;
            if self.slots[slot].is_none() {
                p.write(&path)?;
            } else {
                write_atomic(&path, &bytes)?;
            }
            self.slots[slot] = Some(p);
        } else if self.backup.as_ref() != Some(&p) {
            Self::check_destination(&dir.join("preferences-backup.json"), self.backup.as_ref())?;
            if let Some(old) = &self.backup {
                Self::check_destination(
                    &dir.join("preferences-previous.json"),
                    self.previous.as_ref(),
                )?;
                write_atomic(
                    &dir.join("preferences-previous.json"),
                    &serde_json::to_vec_pretty(old)?,
                )?;
                self.previous = Some(old.clone());
            }
            write_atomic(&dir.join("preferences-backup.json"), &bytes)?;
            self.backup = Some(p);
        }
        Ok(())
    }
}

impl GameFarmerApp {
    pub(crate) fn init_profiles(&mut self) {
        if let Some(dir) = AppSettings::file_path().parent() {
            self.settings_view.profiles = Library::load(dir.into());
            if self.settings_view.profiles.backup.is_none()
                && !self.settings_view.profiles.invalid[3]
                && !self.settings_view.load_failed
            {
                self.backup_profile();
            }
        }
    }
    pub(crate) fn backup_profile(&mut self) {
        if self.settings_view.profiles.dir.is_none() {
            return;
        }
        let p = Profile::capture(self);
        if self.settings_view.profiles.store(3, p).is_err() {
            self.settings_view.profiles.write_error = true;
        }
    }
    pub(super) fn profile_slots(&mut self, ui: &mut egui::Ui) {
        let l = self.language;
        let current = Profile::capture(self);
        let lib = &mut self.settings_view.profiles;
        ui.strong(tr(
            l,
            ["Локальные профили", "Локальні профілі", "Local profiles"],
        ));
        if ui
            .button(tr(
                l,
                [
                    "Перечитать профили",
                    "Перечитати профілі",
                    "Reload profiles",
                ],
            ))
            .clicked()
        {
            if let Some(dir) = lib.dir.clone() {
                *lib = Library::load(dir);
                self.settings_view.message = None;
            }
        }
        if lib.write_error || lib.invalid.contains(&true) {
            ui.colored_label(
                theme::BADGE_AMBER_TEXT,
                tr(
                    l,
                    [
                        "Ошибка файла профиля или копии",
                        "Помилка файлу профілю або копії",
                        "Profile or backup file error",
                    ],
                ),
            );
        }
        for i in 0..5 {
            let slot = match i {
                3 => &lib.backup,
                4 => &lib.previous,
                _ => &lib.slots[i],
            };
            let title = match i {
                3 => tr(l, ["Автокопия", "Автокопія", "Automatic backup"]).into(),
                4 => tr(
                    l,
                    ["Предыдущая копия", "Попередня копія", "Previous backup"],
                )
                .into(),
                _ => format!("{} {}", tr(l, ["Профиль", "Профіль", "Profile"]), i + 1),
            };
            let saved = slot.clone();
            egui::Frame::none()
                .rounding(6.)
                .inner_margin(9.)
                .fill(ui.visuals().faint_bg_color)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized(
                            [145., 28.],
                            egui::Label::new(egui::RichText::new(title).strong()),
                        );
                        if lib.invalid[i] {
                            ui.colored_label(
                                theme::BADGE_AMBER_TEXT,
                                tr(
                                    l,
                                    ["Файл недоступен", "Файл недоступний", "File unavailable"],
                                ),
                            );
                            return;
                        }
                        if saved.is_none() {
                            ui.colored_label(
                                theme::TEXT_PRIMARY,
                                tr(l, ["Пусто", "Порожньо", "Empty"]),
                            );
                        }
                        if let Some(p) = &saved {
                            let swatch = Options {
                                accent: p.accent,
                                ..Default::default()
                            }
                            .accent_color();
                            let (rect, _) = ui
                                .allocate_exact_size(egui::Vec2::splat(12.), egui::Sense::hover());
                            ui.painter().circle_filled(rect.center(), 5., swatch);
                            ui.colored_label(
                                theme::TEXT_PRIMARY,
                                format!(
                                    "{} · {} FPS · {}%",
                                    tr(p.language, ["RU", "UK", "EN"]),
                                    p.fps,
                                    p.opacity
                                ),
                            );
                            if ui
                                .button(tr(l, ["Загрузить", "Завантажити", "Load"]))
                                .clicked()
                            {
                                self.settings_view.message = None;
                                self.settings_view.pending = Some(p.clone());
                                lib.confirm = None;
                            }
                        }
                        if i < 3 {
                            let confirm = lib.confirm == Some(i);
                            if ui
                                .button(if confirm {
                                    tr(l, ["Перезаписать?", "Перезаписати?", "Overwrite?"])
                                } else {
                                    tr(l, ["Сохранить", "Зберегти", "Save"])
                                })
                                .clicked()
                            {
                                if saved.is_some() && !confirm {
                                    lib.confirm = Some(i);
                                } else {
                                    lib.confirm = None;
                                    let ok = lib.store(i, current.clone()).is_ok();
                                    if !ok {
                                        lib.write_error = true;
                                    }
                                    self.settings_view.message = ok.then(|| {
                                        tr(
                                            l,
                                            [
                                                "Профиль сохранён",
                                                "Профіль збережено",
                                                "Profile saved",
                                            ],
                                        )
                                    });
                                }
                            }
                            if confirm
                                && ui
                                    .button(tr(l, ["Отмена", "Скасувати", "Cancel"]))
                                    .clicked()
                            {
                                lib.confirm = None;
                            }
                        }
                    });
                });
        }
    }
}
