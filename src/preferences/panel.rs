use super::*;
use egui::{vec2, Color32, RichText, Ui};
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Page {
    #[default]
    General,
    Appearance,
    Performance,
    Privacy,
    Alerts,
    Data,
    Diagnostics,
    Updates,
}
use Page::*;
const PAGES: [Page; 8] = [
    General,
    Appearance,
    Performance,
    Privacy,
    Alerts,
    Data,
    Diagnostics,
    Updates,
];

impl Page {
    fn label(self, l: Language) -> &'static str {
        tr(
            l,
            match self {
                General => ["Основные", "Загальні", "General"],
                Appearance => ["Внешний вид", "Вигляд", "Appearance"],
                Performance => ["Производительность", "Продуктивність", "Performance"],
                Privacy => ["Конфиденциальность", "Приватність", "Privacy"],
                Alerts => ["Уведомления", "Сповіщення", "Notifications"],
                Data => ["Кеш и данные", "Кеш і дані", "Cache & data"],
                Diagnostics => ["Диагностика", "Діагностика", "Diagnostics"],
                Updates => ["Обновления", "Оновлення", "Updates"],
            },
        )
    }
    fn matches(self, query: &str) -> bool {
        let keys=match self{
 General=>"язык мова language запуск автозапуск автозавантаження startup windows трей tray игры ігри games закрытие згортання",
 Appearance=>"тема фон параллакс масштаб інтерфейс цвет акцент прозрачность колір прозорість opacity accent color автоширина сброс стандартное reset sidebar масштаб theme scale parallax розмір",
 Performance=>"fps частота кадр ліміт экономия енергія економія economy energy animation анимация анімація",
 Privacy=>"приватность конфиденциальность режим безпека безопасность streamer стример стрімер пароль токен token discord phoenix аккаунт обліковий запис account dpapi удалить видалити",
 Alerts=>"звук громкость гучність не беспокоить тихие години quiet hours sound volume час таймер очередь помилка ошибки",
 Data=>"кэш кеш иконки іконки очистка восстановить изображение експорт імпорт импорт экспорт профиль профили профілі profiles резервная копия backup export import json icons",
 Diagnostics=>"проверка состояние перевірка статус отчёт отчет звіт журнал клиент discord ipc интернет сеть мережа report connection anti pause анти пауза",
 Updates=>"версия версія github version check обновление",
 };
        let text = format!(
            "{} {} {} {}",
            self.label(Language::Ru),
            self.label(Language::Uk),
            self.label(Language::En),
            keys
        )
        .to_lowercase();
        query
            .to_lowercase()
            .split_whitespace()
            .all(|q| text.contains(q))
    }
}

fn hint(ui: &mut Ui, s: impl Into<String>) {
    ui.label(
        RichText::new(s.into())
            .size(11.5)
            .color(theme::TEXT_PRIMARY),
    );
}
fn divider(ui: &mut Ui) {
    ui.add_space(7.);
    ui.separator();
    ui.add_space(7.);
}
fn row(ui: &mut Ui, key: &str, value: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(key).color(theme::TEXT_SECONDARY));
        ui.label(RichText::new(value).strong().color(theme::TEXT_PRIMARY));
    });
}

impl GameFarmerApp {
    pub(crate) fn focus_settings_search(&mut self) {
        self.settings_view.focus_search = true;
    }
    fn select_page(&mut self, ctx: &egui::Context, page: Page) {
        if page != self.settings_view.page {
            self.mask_private();
            self.settings_view.confirm_forget = false;
            self.settings_view.reset_style = false;
            self.settings_view.profiles.confirm = None;
            self.settings_view.page = page;
            self.settings_scroll_y = 0.;
            if matches!(page, Diagnostics | Data) {
                self.icon_cache.scan_size(ctx.clone());
            }
        }
    }
    pub(crate) fn settings_panel(&mut self, ui: &mut Ui, t: &I18n) {
        let l = self.language;
        let narrow = ui.available_width() < 660.;
        let frame = egui::Frame::none()
            .fill(self.options.panel_color())
            .rounding(4.)
            .stroke(egui::Stroke::new(1_f32, theme::BORDER_SUBTLE))
            .inner_margin(egui::Margin::same(if narrow { 8. } else { 16. }));
        frame.show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(8., 7.);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t.settings_title)
                        .size(17.)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(theme::outline_button(t.btn_back_upper, theme::TEXT_PRIMARY))
                        .clicked()
                    {
                        self.app_mode = self.prev_mode;
                        self.mask_private();
                    }
                    ui.label(
                        RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                            .size(11.)
                            .color(theme::TEXT_MUTED),
                    );
                });
            });
            ui.separator();
            if self.save_retry.is_some() {
                ui.colored_label(
                    theme::STOP_RED_BORDER,
                    tr(
                        l,
                        [
                            "Настройки не записаны. Повтор через 10 с.",
                            "Налаштування не записано. Повтор через 10 с.",
                            "Save failed. Retrying in 10 s.",
                        ],
                    ),
                );
            }
            if narrow {
                self.navigation(ui, true);
                ui.separator();
                self.settings_content(ui, t);
            } else {
                let h = ui.available_height();
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(183., h),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.set_width(183.);
                            self.navigation(ui, false);
                        },
                    );
                    ui.separator();
                    ui.vertical(|ui| self.settings_content(ui, t));
                });
            }
        });
    }
    fn navigation(&mut self, ui: &mut Ui, narrow: bool) {
        let l = self.language;
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 32.).max(70.);
            let resp = ui.add_sized(
                [w, 27.],
                egui::TextEdit::singleline(&mut self.settings_view.search)
                    .hint_text(tr(
                        l,
                        ["Поиск · Ctrl+F", "Пошук · Ctrl+F", "Search · Ctrl+F"],
                    ))
                    .char_limit(72),
            );
            if std::mem::take(&mut self.settings_view.focus_search) {
                resp.request_focus();
            }
            if ui.small_button("×").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.settings_view.search.clear();
            }
        });
        let pages: Vec<_> = PAGES
            .into_iter()
            .filter(|p| p.matches(&self.settings_view.search))
            .collect();
        if let Some(first) = pages.first() {
            if !pages.contains(&self.settings_view.page) {
                self.select_page(ui.ctx(), *first);
            }
        } else {
            hint(
                ui,
                tr(l, ["Ничего не найдено", "Нічого не знайдено", "No matches"]),
            );
            return;
        }
        if narrow {
            egui::ComboBox::from_id_salt("compact-nav")
                .width(ui.available_width())
                .selected_text(self.settings_view.page.label(l))
                .show_ui(ui, |ui| {
                    for page in pages {
                        if ui
                            .selectable_label(self.settings_view.page == page, page.label(l))
                            .clicked()
                        {
                            self.select_page(ui.ctx(), page);
                        }
                    }
                });
            return;
        }
        let nav = |ui: &mut Ui| {
            for page in pages {
                let label = page.label(l);
                let active = self.settings_view.page == page;
                let size = vec2(ui.available_width(), 32.);
                let btn = egui::Button::new(RichText::new(label).size(12.).color(if active {
                    theme::WHITE_BTN_FG
                } else {
                    theme::TEXT_PRIMARY
                }))
                .fill(if active {
                    self.options.accent_color()
                } else {
                    ui.visuals().extreme_bg_color
                })
                .stroke(egui::Stroke::NONE)
                .rounding(5.)
                .min_size(size);
                if ui.add(btn).clicked() {
                    self.select_page(ui.ctx(), page);
                }
            }
        };
        egui::ScrollArea::vertical()
            .id_salt("settings-nav")
            .show(ui, nav);
    }
    fn settings_content(&mut self, ui: &mut Ui, t: &I18n) {
        let page = self.settings_view.page;
        if !page.matches(&self.settings_view.search) {
            return;
        }
        let l = self.language;
        let out = egui::ScrollArea::vertical()
            .id_salt(("options-body", page))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 7.;
                ui.label(
                    RichText::new(page.label(l))
                        .size(15.)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.add_space(5.);
                self.page_controls(ui, t, page, l);
                ui.add_space(10.);
            });
        self.settings_scroll_y = out.state.offset.y;
    }
    fn page_controls(&mut self, ui: &mut Ui, t: &I18n, page: Page, l: Language) {
        match page {
            General => {
                self.general_controls(ui, t);
                ui.indent("launch-options", |ui| {
                    ui.checkbox(
                        &mut self.options.start_hidden,
                        tr(
                            l,
                            [
                                "При входе запускать в трее",
                                "Під час входу запускати в треї",
                                "Start in tray at sign-in",
                            ],
                        ),
                    );
                    ui.checkbox(
                        &mut self.options.start_games,
                        tr(
                            l,
                            [
                                "При входе запускать ротацию игр",
                                "Під час входу запускати ротацію ігор",
                                "Start game rotation at sign-in",
                            ],
                        ),
                    );
                    hint(
                        ui,
                        tr(
                            l,
                            [
                                "Оба параметра действуют только при автозапуске Windows.",
                                "Обидва параметри діють лише під час автозапуску Windows.",
                                "Both options apply only at Windows sign-in.",
                            ],
                        ),
                    );
                });
            }
            Appearance => {
                self.appearance_controls(ui, t);
                divider(ui);
                ui.label(tr(l, ["Цвет акцента", "Колір акценту", "Accent color"]));
                ui.horizontal_wrapped(|ui| {
                    for i in 0..4 {
                        let color = Options {
                            accent: i,
                            ..self.options
                        }
                        .accent_color();
                        if ui
                            .add_sized(
                                [42., 28.],
                                egui::Button::new(
                                    RichText::new(if self.options.accent == i {
                                        "✓"
                                    } else {
                                        ""
                                    })
                                    .color(Color32::BLACK),
                                )
                                .fill(color),
                            )
                            .clicked()
                        {
                            self.options.accent = i;
                        }
                    }
                });
                ui.label(tr(
                    l,
                    [
                        "Непрозрачность панелей",
                        "Непрозорість панелей",
                        "Panel opacity",
                    ],
                ));
                ui.scope(|ui| {
                    ui.spacing_mut().slider_width = (ui.available_width() - 90.).clamp(80., 280.);
                    ui.visuals_mut().widgets.inactive.bg_fill = Color32::from_rgb(65, 72, 87);
                    ui.visuals_mut().selection.bg_fill = self.options.accent_color();
                    ui.add(
                        egui::Slider::new(&mut self.options.opacity, 45..=100)
                            .suffix("%")
                            .trailing_fill(true),
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(tr(
                            l,
                            ["Автоширина меню", "Автоширина меню", "Auto sidebar width"],
                        ))
                        .clicked()
                    {
                        self.options.sidebar_expanded = None;
                    }
                    if ui
                        .button(tr(
                            l,
                            [
                                "Вернуть стандартное оформление…",
                                "Відновити оформлення…",
                                "Restore default appearance…",
                            ],
                        ))
                        .clicked()
                    {
                        self.settings_view.reset_style = true;
                    }
                });
                if self.settings_view.reset_style {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr(
                            l,
                            [
                                "Вернуть исходные тему, масштаб, акцент и непрозрачность?",
                                "Відновити тему, масштаб, акцент і непрозорість?",
                                "Reset theme, scale, accent and opacity?",
                            ],
                        ));
                        if ui.button(tr(l, ["Сбросить", "Скинути", "Reset"])).clicked()
                        {
                            super::transfer::Profile::appearance_defaults(self).apply(self);
                            self.settings_view.reset_style = false;
                        }
                        if ui
                            .button(tr(l, ["Отмена", "Скасувати", "Cancel"]))
                            .clicked()
                        {
                            self.settings_view.reset_style = false;
                        }
                    });
                }
            }
            Performance => {
                ui.checkbox(
                    &mut self.options.economy,
                    tr(l, ["Экономичный режим", "Економний режим", "Economy mode"]),
                );
                hint(ui,tr(l,["Отключает параллакс и снижает частоту обновлений в простое до 5 кадров/с.","Вимикає паралакс і знижує частоту в режимі очікування до 5 кадрів/с.","Disables parallax and reduces idle refresh to 5 FPS."]));
                divider(ui);
                ui.label(tr(
                    l,
                    [
                        "Частота анимации фона",
                        "Частота анімації фону",
                        "Background animation rate",
                    ],
                ));
                ui.add_enabled_ui(!self.options.economy, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for fps in [15, 30, 60, 120] {
                            ui.selectable_value(&mut self.options.fps, fps, format!("{fps} FPS"));
                        }
                    });
                });
                hint(
                    ui,
                    tr(
                        l,
                        [
                            "Ввод и системные события могут вызвать дополнительную перерисовку.",
                            "Введення та системні події можуть спричинити додаткові кадри.",
                            "Input and system events can trigger extra frames.",
                        ],
                    ),
                );
            }
            Privacy => {
                self.privacy_options(ui);
                divider(ui);
                self.privacy_controls(ui, t);
            }
            Alerts => self.alert_options(ui),
            Data => {
                self.data_options(ui);
                divider(ui);
                self.icon_cache.settings_ui(ui, l);
            }
            Diagnostics => {
                self.diagnostics(ui);
                divider(ui);
                self.client_controls(ui, t);
            }
            Updates => {
                row(
                    ui,
                    tr(l, ["Версия", "Версія", "Version"]),
                    env!("CARGO_PKG_VERSION"),
                );
                self.update_controls(ui, t);
            }
        }
    }
    fn privacy_options(&mut self, ui: &mut Ui) {
        let l = self.language;
        if ui
            .checkbox(
                &mut self.options.streamer,
                tr(l, ["Режим стримера", "Режим стрімера", "Streamer mode"]),
            )
            .changed()
        {
            self.mask_private();
            self.show_logs_drawer = false;
        }
        hint(ui,tr(l,["Скрывает журнал и запрещает показ токена. Имя аккаунта не выводится.","Приховує журнал і забороняє показ токена. Ім’я облікового запису не відображається.","Hides logs and disables token reveal. Account names are omitted."]));
        let mut remember = self.remember_token;
        if ui
            .checkbox(
                &mut remember,
                tr(
                    l,
                    [
                        "Хранить токен между запусками (Windows DPAPI)",
                        "Зберігати токен між запусками (Windows DPAPI)",
                        "Remember token between runs (Windows DPAPI)",
                    ],
                ),
            )
            .changed()
        {
            self.change_storage(remember);
        }
        if self.remember_token
            && self.discord_token.is_some()
            && self.stored_encrypted_token.is_none()
        {
            ui.colored_label(
                theme::BADGE_AMBER_TEXT,
                tr(
                    l,
                    [
                        "Шифрование не удалось. Токен только в памяти.",
                        "Шифрування не вдалося. Токен лише у пам’яті.",
                        "Encryption failed. Using memory only.",
                    ],
                ),
            );
        }
        hint(ui,tr(l,["Отключите хранение для работы до выхода. Старые резервные копии не изменяются.","Вимкніть збереження для роботи до виходу. Старі копії не змінюються.","Disable to keep the token only until exit. Existing backups are unchanged."]));
        if self.settings_view.confirm_forget {
            ui.label(tr(
                l,
                [
                    "Остановить квесты, забыть аккаунт и включить безопасный режим?",
                    "Зупинити завдання, забути обліковий запис та перейти в безпечний режим?",
                    "Stop quests, forget the account and enable safe mode?",
                ],
            ));
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button(tr(l, ["Подтвердить", "Підтвердити", "Confirm"]))
                    .clicked()
                {
                    self.settings_view.forgotten = true;
                    self.remember_token = false;
                    self.set_operating_mode(OperatingMode::PhoenixNoQuests, ui.ctx());
                    self.save_retry = None;
                    self.persist_settings();
                }
                if ui
                    .button(tr(l, ["Отмена", "Скасувати", "Cancel"]))
                    .clicked()
                {
                    self.settings_view.confirm_forget = false;
                }
            });
        } else if ui
            .add(theme::outline_button(
                tr(
                    l,
                    [
                        "Удалить данные аккаунта из приложения",
                        "Видалити дані облікового запису з програми",
                        "Forget account on this device",
                    ],
                ),
                theme::TEXT_PRIMARY,
            ))
            .clicked()
        {
            self.settings_view.confirm_forget = true;
        }
    }
    fn alert_options(&mut self, ui: &mut Ui) {
        let l = self.language;
        for event in [Alert::Timer, Alert::Queue, Alert::Connection, Alert::Update] {
            ui.checkbox(&mut self.options.alerts[event as usize], event.label(l));
        }
        divider(ui);
        ui.checkbox(
            &mut self.options.sound,
            tr(
                l,
                ["Звук уведомлений", "Звук сповіщень", "Notification sound"],
            ),
        );
        ui.add_enabled_ui(self.options.sound, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::Slider::new(&mut self.options.volume, 0..=100)
                        .suffix(" %")
                        .text(tr(l, ["Громкость", "Гучність", "Volume"])),
                );
                if ui
                    .button(tr(l, ["Прослушать", "Прослухати", "Preview"]))
                    .clicked()
                {
                    play_tone(self.options.volume);
                }
            });
        });
        divider(ui);
        ui.checkbox(
            &mut self.options.quiet,
            tr(l, ["Не беспокоить", "Не турбувати", "Do not disturb"]),
        );
        ui.add_enabled_ui(self.options.quiet, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr(l, ["С", "З", "From"]));
                ui.add(
                    egui::DragValue::new(&mut self.options.from)
                        .range(0..=23)
                        .suffix(":00"),
                );
                ui.label(tr(l, ["до", "до", "to"]));
                ui.add(
                    egui::DragValue::new(&mut self.options.until)
                        .range(0..=23)
                        .suffix(":00"),
                );
            });
        });
        hint(
            ui,
            tr(
                l,
                [
                    "Местное время. Одинаковые часы отключают уведомления на весь день.",
                    "Місцевий час. Однакові години вимикають сповіщення на весь день.",
                    "Local time. Matching hours mute notifications all day.",
                ],
            ),
        );
    }
    fn data_options(&mut self, ui: &mut Ui) {
        if self.settings_view.pending.is_none() {
            ui.add_enabled_ui(self.settings_view.transfer.is_none(), |ui| {
                self.profile_slots(ui)
            });
            divider(ui);
        }
        let l = self.language;
        hint(ui,tr(l,["В файл JSON входят язык, оформление, производительность, уведомления, сворачивание и защита запущенных игр. Аккаунт, история и автозапуск исключены.","JSON містить мову, оформлення, продуктивність, сповіщення, згортання і захист запущених ігор. Обліковий запис, історію та автозапуск виключено.","JSON includes language, appearance, performance, alerts, tray behavior and protection for running games. Account, history and startup are excluded."]));
        if let Some(profile) = self.settings_view.pending.as_ref() {
            let changes = profile.differences(self);
            if changes.is_empty() {
                ui.label(tr(
                    l,
                    [
                        "Настройки уже совпадают",
                        "Налаштування вже збігаються",
                        "Settings already match",
                    ],
                ));
            } else {
                ui.strong(tr(
                    l,
                    [
                        "Изменятся параметры",
                        "Зміняться параметри",
                        "Settings that will change",
                    ],
                ));
                ui.label(changes.join(" · "));
            }
            ui.horizontal_wrapped(|ui| {
                if !changes.is_empty()
                    && ui
                        .button(tr(l, ["Применить", "Застосувати", "Apply"]))
                        .clicked()
                {
                    if let Some(p) = self.settings_view.pending.take() {
                        p.apply(self);
                    }
                    self.settings_view.message = Some(tr(
                        self.language,
                        ["Профиль применён", "Профіль застосовано", "Profile applied"],
                    ));
                }
                let dismiss = if changes.is_empty() {
                    tr(
                        l,
                        ["Назад к профилям", "Назад до профілів", "Back to profiles"],
                    )
                } else {
                    tr(l, ["Отмена", "Скасувати", "Cancel"])
                };
                if ui.button(dismiss).clicked() {
                    self.settings_view.pending = None;
                }
            });
        } else {
            ui.add_enabled_ui(self.settings_view.transfer.is_none(), |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (save, label) in [
                        (true, ["Экспорт JSON", "Експорт JSON", "Export JSON"]),
                        (false, ["Импорт JSON", "Імпорт JSON", "Import JSON"]),
                    ] {
                        if ui
                            .add(theme::outline_button(tr(l, label), theme::TEXT_PRIMARY))
                            .clicked()
                        {
                            self.begin_transfer(save, ui.ctx().clone());
                        }
                    }
                });
            });
        }
        if let Some(msg) = self.settings_view.message {
            ui.label(msg);
        }
    }
    pub(super) fn diagnostic_rows(&self) -> Vec<(&'static str, String)> {
        let l = self.language;
        let ok = tr(l, ["В норме", "У нормі", "OK"]);
        let state = match self.discord_client_status.running_kind {
            Some(anti_pause::DiscordClientRuntime::Electron) => "Electron",
            Some(anti_pause::DiscordClientRuntime::Phoenix) => "Phoenix",
            None => tr(l, ["Не запущен", "Не запущено", "Not running"]),
        };
        let conn = if self.ipc_status.connected {
            tr(l, ["Подключён", "Підключено", "Connected"])
        } else if self.ipc_status.available_pipes.is_empty() {
            tr(l, ["Недоступен", "Недоступно", "Unavailable"])
        } else {
            tr(l, ["Доступен", "Доступно", "Available"])
        };
        let net = if self.detectable_sync_rx.is_some() {
            tr(l, ["Проверка…", "Перевірка…", "Checking…"])
        } else {
            match self.settings_view.catalog_online {
                Some(true) => ok,
                Some(false) => tr(l, ["Ошибка", "Помилка", "Failed"]),
                None => tr(l, ["Нет данных", "Немає даних", "Unknown"]),
            }
        };
        let cache = self
            .icon_cache
            .cache_summary()
            .map(|(n, b)| format!("{n} PNG · {:.1} KiB", b as f64 / 1024.))
            .unwrap_or_else(|| "—".to_string());
        vec![
            (
                tr(l, ["Версия", "Версія", "Version"]),
                env!("CARGO_PKG_VERSION").into(),
            ),
            ("Discord", state.into()),
            ("IPC", conn.into()),
            (
                tr(
                    l,
                    [
                        "Сеть · каталог Discord",
                        "Мережа · каталог Discord",
                        "Network · Discord catalog",
                    ],
                ),
                net.into(),
            ),
            (
                tr(l, ["Игр в каталоге", "Ігор у каталозі", "Catalog games"]),
                self.all_games.len().to_string(),
            ),
            (
                tr(l, ["Настройки", "Налаштування", "Settings"]),
                if self.save_retry.is_some() || self.settings_view.load_failed {
                    tr(l, ["Ошибка файла", "Помилка файлу", "File error"])
                } else {
                    ok
                }
                .into(),
            ),
            (tr(l, ["Кеш иконок", "Кеш іконок", "Icon cache"]), cache),
            (
                tr(
                    l,
                    ["Активные процессы", "Активні процеси", "Active processes"],
                ),
                self.running_processes.len().to_string(),
            ),
        ]
    }
    fn diagnostics(&mut self, ui: &mut Ui) {
        let l = self.language;
        let rows = self.diagnostic_rows();
        egui::Frame::none()
            .fill(ui.visuals().faint_bg_color)
            .rounding(6.)
            .inner_margin(10.)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::Grid::new("diag-grid")
                    .num_columns(2)
                    .striped(false)
                    .spacing([18., 5.])
                    .show(ui, |ui| {
                        for (k, v) in &rows {
                            ui.label(RichText::new(*k).color(theme::TEXT_PRIMARY));
                            ui.label(RichText::new(v).strong().color(Color32::WHITE));
                            ui.end_row();
                        }
                    });
            });
        ui.add_space(8.);
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(tr(
                    l,
                    ["Проверить ещё раз", "Перевірити ще раз", "Run checks"],
                ))
                .clicked()
            {
                self.ipc_status = self.discord_ipc.status();
                self.discord_client_status = anti_pause::detect_discord_client_status();
                self.icon_cache.scan_size(ui.ctx().clone());
                self.start_detectable_sync(ui.ctx().clone());
            }
            if ui
                .button(tr(
                    l,
                    ["Скопировать отчёт", "Копіювати звіт", "Copy report"],
                ))
                .clicked()
            {
                ui.ctx().copy_text(
                    rows.iter()
                        .map(|(k, v)| format!("{k}: {v}"))
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
                self.settings_view.copied = Some(Instant::now());
            }
        });
        if self
            .settings_view
            .copied
            .is_some_and(|x| x.elapsed() < Duration::from_secs(3))
        {
            ui.label(tr(
                l,
                ["Отчёт скопирован", "Звіт скопійовано", "Report copied"],
            ));
        }
        hint(
            ui,
            tr(
                l,
                [
                    "Проверка обновляет публичный каталог. В отчёте только показатели выше.",
                    "Перевірка оновлює публічний каталог. У звіті лише показники вище.",
                    "Checks refresh the public catalog. The report contains only the rows above.",
                ],
            ),
        );
    }
}
