use super::*;
use chrono::{Datelike, Days, NaiveDate};
use egui::{vec2, Color32, RichText, Ui};
use preferences::tr;
use std::collections::BTreeMap;

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Activity {
    seconds: u64,
    games: BTreeMap<u64, u64>,
    days: BTreeMap<NaiveDate, u64>,
}
#[derive(Default)]
pub(crate) struct Dashboard {
    activity: Activity,
    path: Option<PathBuf>,
    since: Option<Instant>,
    error: bool,
    month: bool,
    calendar: Option<NaiveDate>,
    ranking: Option<Vec<(String, u64)>>,
    retry_at: Option<Instant>,
}
impl Dashboard {
    pub fn load(path: &Path) -> Self {
        let mut d = Self {
            since: Some(Instant::now()),
            ..Self::default()
        };
        match std::fs::read(path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(a) => d.activity = a,
                Err(_) => {
                    d.error = true;
                    return d;
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {
                d.error = true;
                return d;
            }
        }
        d.path = Some(path.into());

        d
    }
    pub fn record(&mut self, id: &str) {
        let day = Local::now().date_naive();
        let n = self.activity.days.entry(day).or_default();
        *n = n.saturating_add(1);
        if let Some(id) = id.parse::<u64>().ok().filter(|x| *x != 0) {
            self.ranking = None;
            let n = self.activity.games.entry(id).or_default();
            *n = n.saturating_add(1);
        }
    }
    fn uptime(&self) -> u64 {
        self.activity
            .seconds
            .saturating_add(self.since.map_or(0, |x| x.elapsed().as_secs()))
    }
    pub fn invalidate_catalog(&mut self) {
        self.ranking = None;
    }
    fn update_ranking(&mut self, catalog: &[DbGame]) {
        if self.ranking.is_some() {
            return;
        }
        let mut top: Vec<_> = self
            .activity
            .games
            .iter()
            .map(|(&id, &n)| (id, n))
            .collect();
        top.sort_unstable_by_key(|&(id, n)| (std::cmp::Reverse(n), id));
        self.ranking = Some(
            top.into_iter()
                .take(10)
                .map(|(id, n)| {
                    let key = id.to_string();
                    (
                        catalog
                            .iter()
                            .find(|g| g.id == key)
                            .map_or_else(|| "—".to_owned(), |g| g.name.clone()),
                        n,
                    )
                })
                .collect(),
        );
    }
    fn active_month(&self, today: NaiveDate) -> NaiveDate {
        self.calendar
            .unwrap_or(today)
            .min(today)
            .with_day(1)
            .unwrap()
    }
    fn move_month(&mut self, today: NaiveDate, forward: bool) {
        let current = self.active_month(today);
        let step = chrono::Months::new(1);
        let target = if forward {
            current.checked_add_months(step)
        } else {
            current.checked_sub_months(step)
        };
        if let Some(date) = target {
            self.calendar = (date < today.with_day(1).unwrap()).then_some(date);
        }
    }
    pub fn tick(&mut self) {
        if self.path.is_none() {
            return;
        }
        let due = self.retry_at.map_or_else(
            || self.since.is_some_and(|x| x.elapsed().as_secs() >= 60),
            |t| Instant::now() >= t,
        );
        if due {
            self.flush();
        }
    }
    fn account_time(&mut self, now: Instant) {
        if let Some(start) = self.since {
            let whole = now.saturating_duration_since(start).as_secs();
            self.activity.seconds = self.activity.seconds.saturating_add(whole);
            self.since = Some(start + Duration::from_secs(whole));
        }
    }
    pub fn flush(&mut self) {
        if self.path.is_none() {
            return;
        }
        self.account_time(Instant::now());
        let Some(path) = &self.path else { return };
        self.error = serde_json::to_vec(&self.activity)
            .map_err(std::io::Error::other)
            .and_then(|v| write_atomic(path, &v))
            .is_err();
        self.retry_at = self.error.then(|| Instant::now() + Duration::from_secs(10));
    }
}

pub fn tray_labels(l: Language) -> [&'static str; 3] {
    [
        tr(l, ["Настройки", "Налаштування", "Settings"]),
        tr(l, ["Статистика", "Статистика", "Statistics"]),
        tr(
            l,
            ["Вкл. / выкл. звук", "Увімк. / вимк. звук", "Toggle sound"],
        ),
    ]
}
impl GameFarmerApp {
    pub(crate) fn navigate(&mut self, mode: AppMode, ctx: &egui::Context) {
        if mode == self.app_mode {
            return;
        }
        self.mask_private();
        if mode == AppMode::Settings {
            self.prev_mode = self.app_mode;
        }
        self.app_mode = mode;
        if mode == AppMode::Quests
            && self.operating_mode.allow_api()
            && self.quests_list.is_empty()
            && !self.quests_loading
        {
            self.start_quests_sync(ctx.clone());
        }
    }
    pub(crate) fn sidebar(&mut self, ctx: &egui::Context, t: &I18n) {
        let room = ctx.screen_rect().width();
        let large = self.options.sidebar_expanded.unwrap_or(room >= 1060.) && room >= 690.;
        let width = if large { 154. } else { 50. };
        let accent = self.options.accent_color();
        ctx.style_mut(|s| {
            s.visuals.selection.bg_fill =
                Color32::from_rgb(accent.r() / 5, accent.g() / 5, accent.b() / 5);
            s.visuals.selection.stroke = egui::Stroke::new(1_f32, Color32::WHITE);
            s.visuals.hyperlink_color = accent;
        });
        egui::SidePanel::left("navigation")
            .resizable(false)
            .exact_width(width)
            .frame(
                egui::Frame::none()
                    .fill(self.options.panel_color())
                    .inner_margin(egui::Margin::symmetric(7., 12.)),
            )
            .show(ctx, |ui| {
                self.options.style_content(ui);
                ui.spacing_mut().item_spacing.y = 8.;
                let expand_label = if large {
                    tr(self.language, ["Свернуть", "Згорнути", "Collapse"])
                } else {
                    tr(
                        self.language,
                        ["Раскрыть меню", "Розгорнути меню", "Expand menu"],
                    )
                };
                if room >= 690. {
                    let text = if large {
                        format!("‹   {}", expand_label.to_uppercase())
                    } else {
                        "☰".into()
                    };
                    if ui
                        .add_sized(
                            [ui.available_width(), 28.],
                            theme::outline_button(&text, theme::TEXT_PRIMARY),
                        )
                        .on_hover_text(expand_label)
                        .clicked()
                    {
                        self.options.sidebar_expanded = Some(!large);
                    }
                    ui.separator();
                }
                let labels = tray_labels(self.language);
                let pending = self.quests_list.iter().filter(|q| !q.completed).count();
                let quests = if pending > 0 {
                    format!("{} ({pending})", t.tab_quests_upper)
                } else {
                    t.tab_quests_upper.to_string()
                };
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (mode, label) in [
                        (AppMode::SingleGame, t.tab_catalog_upper),
                        (AppMode::RandomBatch, t.tab_autofarm_upper),
                        (AppMode::Quests, &quests),
                        (AppMode::Statistics, labels[1]),
                        (AppMode::Settings, labels[0]),
                    ] {
                        if mode == AppMode::Quests && !self.operating_mode.quests_tab_visible() {
                            continue;
                        }
                        let on = mode == self.app_mode;
                        let (rect, response) = ui.allocate_exact_size(
                            vec2(ui.available_width(), 36.),
                            egui::Sense::click(),
                        );
                        let hover = response.hovered() || response.has_focus();
                        let (fill, stroke, ink) = if on {
                            (accent, accent, theme::WHITE_BTN_FG)
                        } else if hover {
                            (
                                self.options.nested_color(theme::BG_SURFACE_HOVER),
                                accent,
                                accent,
                            )
                        } else {
                            (
                                ui.visuals().extreme_bg_color,
                                theme::BORDER_SUBTLE,
                                theme::TEXT_PRIMARY,
                            )
                        };
                        ui.painter().rect(
                            rect,
                            5.,
                            fill,
                            egui::Stroke::new(theme::BTN_STROKE_W, stroke),
                        );
                        let center = if large {
                            response.rect.left_center() + vec2(18., 0.)
                        } else {
                            response.rect.center()
                        };
                        navigation_icon(ui, mode, center, ink);
                        if large {
                            let label = label.to_uppercase();
                            ui.painter().text(
                                center + vec2(17., 0.),
                                egui::Align2::LEFT_CENTER,
                                label,
                                egui::FontId::proportional(11.5),
                                ink,
                            );
                        }
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label)
                        });
                        if response.on_hover_text(label).clicked() {
                            self.navigate(mode, ctx);
                        }
                    }
                });
            });
    }
    fn countdown(&self) -> (String, f32) {
        let total = u64::from(self.interval_minutes) * 60;
        let left = total.saturating_sub(self.session.elapsed(Instant::now()).as_secs());
        (
            format!("{:02}:{:02}", left / 60, left % 60),
            1. - left as f32 / total.max(1) as f32,
        )
    }
    pub fn tray_status(&self) -> String {
        let l = self.language;
        let status = match self.session.kind() {
            None => tr(l, ["Остановлено", "Зупинено", "Stopped"]).to_string(),
            Some(RunKind::Queue) => {
                tr(l, ["Очередь активна", "Черга активна", "Queue active"]).to_string()
            }
            Some(_) => format!(
                "{} {}",
                tr(l, ["Осталось", "Залишилося", "Remaining"]),
                self.countdown().0
            ),
        };
        format!(
            "Discord · {status} · {} {}",
            tr(l, ["Звук", "Звук", "Sound"]),
            if self.options.sound { "✓" } else { "–" }
        )
    }
    pub fn rotation_progress(&self, ui: &mut Ui) {
        if self.session.kind() != Some(RunKind::Random) {
            return;
        }
        let (time, value) = self.countdown();
        ui.horizontal(|ui| {
            ui.label(tr(
                self.language,
                ["До смены игр", "До зміни ігор", "Next rotation"],
            ));
            ui.monospace(time);
        });
        ui.add(
            egui::ProgressBar::new(value)
                .fill(self.options.accent_color())
                .desired_height(7.),
        );
    }
    pub fn statistics_ui(&mut self, ui: &mut Ui) {
        let l = self.language;
        let accent = self.options.accent_color();
        let today = Local::now().date_naive();
        let d = &mut self.dashboard;
        d.update_ranking(&self.all_games);
        egui::Frame::none()
            .fill(self.options.panel_color())
            .inner_margin(15.)
            .rounding(9.)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .id_salt("statistics")
                    .show(ui, |ui| {
                        ui.heading(
                            RichText::new(tray_labels(l)[1])
                                .color(Color32::WHITE)
                                .strong(),
                        );
                        if d.error {
                            ui.colored_label(
                                theme::BADGE_AMBER_TEXT,
                                tr(
                                    l,
                                    [
                                        "Ошибка файла статистики",
                                        "Помилка файлу статистики",
                                        "Statistics file error",
                                    ],
                                ),
                            );
                        }
                        ui.spacing_mut().item_spacing.y = 8.;
                        let sec = d.uptime();
                        let width = ui.available_width();
                        let stacked = width < 470.;
                        let cell = if stacked {
                            width
                        } else {
                            ((width - 2. * ui.spacing().item_spacing.x) / 3.).floor() - 1.
                        };
                        let metrics = |ui: &mut Ui| {
                            for (label, val) in [
                                (
                                    tr(l, ["Время работы", "Час роботи", "App uptime"]),
                                    format!(
                                        "{:02}:{:02}:{:02}",
                                        sec / 3600,
                                        sec / 60 % 60,
                                        sec % 60
                                    ),
                                ),
                                (
                                    tr(
                                        l,
                                        [
                                            "Уникальных игр с ID",
                                            "Унікальних ігор з ID",
                                            "Unique game IDs",
                                        ],
                                    ),
                                    d.activity.games.len().to_string(),
                                ),
                                (
                                    tr(
                                        l,
                                        ["Запусков сегодня", "Запусків сьогодні", "Launches today"],
                                    ),
                                    d.activity
                                        .days
                                        .get(&today)
                                        .copied()
                                        .unwrap_or_default()
                                        .to_string(),
                                ),
                            ] {
                                egui::Frame::none()
                                    .fill(ui.visuals().faint_bg_color)
                                    .inner_margin(12.)
                                    .rounding(7.)
                                    .show(ui, |ui| {
                                        ui.vertical(|ui| {
                                            ui.set_width(cell - 24.);
                                            ui.label(RichText::new(label).size(12.));
                                            ui.label(RichText::new(val).size(20.).color(accent));
                                        });
                                    });
                            }
                        };
                        if stacked {
                            ui.vertical(metrics);
                        } else {
                            ui.horizontal_top(metrics);
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(tr(l, ["Запуски игр", "Запуски ігор", "Game launches"]));
                            ui.selectable_value(
                                &mut d.month,
                                false,
                                tr(l, ["7 дней", "7 днів", "7 days"]),
                            );
                            ui.selectable_value(
                                &mut d.month,
                                true,
                                tr(l, ["30 дней", "30 днів", "30 days"]),
                            );
                        });
                        let n = if d.month { 30 } else { 7 };
                        let days: Vec<_> = (0..n)
                            .rev()
                            .map(|i| {
                                let day = today - Days::new(i);
                                (day, d.activity.days.get(&day).copied().unwrap_or_default())
                            })
                            .collect();
                        let max = days.iter().map(|x| x.1).max().unwrap_or(1).max(1);
                        let (rect, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), 108.),
                            egui::Sense::hover(),
                        );
                        ui.painter()
                            .rect_filled(rect, 5., ui.visuals().faint_bg_color);
                        for i in 1..5 {
                            ui.painter().hline(
                                rect.x_range(),
                                rect.top() + rect.height() * i as f32 / 5.,
                                egui::Stroke::new(1_f32, Color32::from_white_alpha(48)),
                            );
                        }
                        if days.iter().all(|(_, v)| *v == 0) {
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                tr(l, ["Пока нет данных", "Поки немає даних", "No data yet"]),
                                egui::FontId::proportional(14.),
                                theme::TEXT_PRIMARY,
                            );
                        }
                        let w = rect.width() / n as f32;
                        for (i, (day, value)) in days.iter().enumerate() {
                            let x = rect.left() + i as f32 * w;
                            let bar = egui::Rect::from_min_size(
                                egui::pos2(x, rect.top()),
                                vec2((w - 3.).max(1.), 108.),
                            );

                            let h = 108. * *value as f32 / max as f32;
                            if *value > 0 {
                                ui.painter().rect_filled(
                                    egui::Rect::from_min_max(
                                        egui::pos2(x, bar.bottom() - h.max(2.)),
                                        bar.max,
                                    ),
                                    2.,
                                    accent,
                                );
                            }
                            ui.interact(bar, ui.id().with(i), egui::Sense::hover())
                                .on_hover_text(format!("{day} · {value}"));
                        }
                        let sum: u128 = days.iter().map(|(_, v)| u128::from(*v)).sum();
                        let active_days = days.iter().filter(|(_, v)| *v > 0).count();
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!("{}  —  {}", days[0].0, today));
                            ui.strong(format!(
                                "{} {sum}",
                                tr(l, ["Всего запусков", "Усього запусків", "Total launches"])
                            ));
                            ui.label(format!(
                                "{} {active_days}/{n}",
                                tr(l, ["Активных дней", "Активних днів", "Active days"])
                            ));
                        });
                        ui.separator();
                        let top = d.ranking.as_deref().unwrap_or_default();
                        ui.strong(tr(
                            l,
                            [
                                "Топ-10 за всё время",
                                "Топ-10 за весь час",
                                "All-time top 10",
                            ],
                        ));
                        if top.is_empty() {
                            ui.label(tr(
                                l,
                                [
                                    "Нет запусков с ID игры",
                                    "Немає запусків з ID гри",
                                    "No launches with a game ID",
                                ],
                            ));
                        }
                        for (i, (title, count)) in top.iter().enumerate() {
                            let name = if self.options.streamer {
                                "•••"
                            } else {
                                title.as_str()
                            };
                            ui.label(format!("{}.  {}   ·   {}", i + 1, name, count));
                        }
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(tr(
                                l,
                                [
                                    "Календарь активности",
                                    "Календар активності",
                                    "Activity calendar",
                                ],
                            ));
                            if ui
                                .button("‹")
                                .on_hover_text(tr(
                                    l,
                                    ["Предыдущий месяц", "Попередній місяць", "Previous month"],
                                ))
                                .clicked()
                            {
                                d.move_month(today, false);
                            }
                            ui.monospace(d.active_month(today).format("%m.%Y").to_string());
                            let past = d.active_month(today) < today.with_day(1).unwrap();
                            if ui
                                .add_enabled(past, egui::Button::new("›"))
                                .on_hover_text(tr(
                                    l,
                                    ["Следующий месяц", "Наступний місяць", "Next month"],
                                ))
                                .clicked()
                            {
                                d.move_month(today, true);
                            }
                            if ui
                                .add_enabled(
                                    past,
                                    egui::Button::new(tr(l, ["Сегодня", "Сьогодні", "Today"])),
                                )
                                .clicked()
                            {
                                d.calendar = None;
                            }
                        });
                        let first = d.active_month(today);
                        egui::Grid::new("calendar")
                            .min_col_width(28.)
                            .spacing([6., 4.])
                            .show(ui, |ui| {
                                for day in tr(
                                    l,
                                    [
                                        "Пн Вт Ср Чт Пт Сб Вс",
                                        "Пн Вт Ср Чт Пт Сб Нд",
                                        "Mo Tu We Th Fr Sa Su",
                                    ],
                                )
                                .split_whitespace()
                                {
                                    ui.add_sized([28., 20.], egui::Label::new(day));
                                }
                                ui.end_row();

                                for _ in 0..first.weekday().num_days_from_monday() {
                                    ui.label("");
                                }
                                for number in 1..=31 {
                                    let Some(day) = first.with_day(number) else {
                                        break;
                                    };
                                    let count =
                                        d.activity.days.get(&day).copied().unwrap_or_default();
                                    let ink = if day == today {
                                        theme::WHITE_BTN_FG
                                    } else if count > 0 {
                                        accent
                                    } else if day > today {
                                        theme::TEXT_MUTED
                                    } else {
                                        theme::TEXT_PRIMARY
                                    };
                                    ui.add_sized(
                                        [28., 24.],
                                        egui::Button::new(
                                            RichText::new(format!("{number:02}")).color(ink),
                                        )
                                        .fill(if day == today {
                                            accent
                                        } else {
                                            Color32::TRANSPARENT
                                        })
                                        .stroke(egui::Stroke::NONE)
                                        .sense(egui::Sense::hover()),
                                    )
                                    .on_hover_text(format!("{day} · {count}"));
                                    if day.weekday() == chrono::Weekday::Sun {
                                        ui.end_row();
                                    }
                                }
                            });
                    });
            });
    }
}

fn navigation_icon(ui: &Ui, mode: AppMode, c: egui::Pos2, color: Color32) {
    let painter = ui.painter();
    let pen = egui::Stroke::new(1.6_f32, color);
    match mode {
        AppMode::SingleGame => {
            for x in [-4.5, 4.5] {
                for y in [-4.5, 4.5] {
                    painter.rect_stroke(
                        egui::Rect::from_center_size(c + vec2(x, y), vec2(6., 6.)),
                        1.,
                        pen,
                    );
                }
            }
        }
        AppMode::Statistics => {
            for (x, h) in [(-6., 7.), (0., 15.), (6., 11.)] {
                painter.rect_filled(
                    egui::Rect::from_min_size(c + vec2(x - 2., 7. - h), vec2(4., h)),
                    1.,
                    color,
                );
            }
        }
        AppMode::Settings => {
            for (y, x) in [(-6., -3.), (0., 4.), (6., -1.)] {
                painter.line_segment([c + vec2(-8., y), c + vec2(8., y)], pen);
                painter.circle_filled(c + vec2(x, y), 2.5, color);
            }
        }
        AppMode::RandomBatch | AppMode::Quests => {
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                if mode == AppMode::Quests {
                    "★"
                } else {
                    "↻"
                },
                egui::FontId::proportional(19.),
                color,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn statistics_fit_narrow_and_wide_panels() {
        let mut app = GameFarmerApp::from_settings(AppSettings::default(), AutoUpdater::new());
        app.dashboard.record("1");
        let ctx = egui::Context::default();
        for width in [340., 460., 510., 840.] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(width, 420.),
                )),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let right = ui.max_rect().right();
                    app.statistics_ui(ui);
                    assert!(
                        ui.min_rect().right() <= right + 1.,
                        "panel width {width}, content {:?}",
                        ui.min_rect()
                    );
                });
            });
        }
    }

    #[test]
    fn elapsed_fraction_survives_flushes() {
        let start = Instant::now();
        let mut d = Dashboard {
            since: Some(start),
            ..Default::default()
        };
        d.account_time(start + Duration::from_millis(60600));
        d.account_time(start + Duration::from_millis(121200));
        assert_eq!(d.activity.seconds, 121);
    }

    #[test]
    fn calendar_clamps_future_and_crosses_year_boundary() {
        let mut d = Dashboard::default();
        let today = NaiveDate::from_ymd_opt(2024, 3, 31).unwrap();
        d.move_month(today, false);
        assert_eq!(d.active_month(today).with_day(29).unwrap().month(), 2);
        d.move_month(today, false);
        d.move_month(today, false);
        assert_eq!(
            d.active_month(today),
            NaiveDate::from_ymd_opt(2023, 12, 1).unwrap()
        );
        for _ in 0..4 {
            d.move_month(today, true);
        }
        assert_eq!(d.active_month(today), today.with_day(1).unwrap());
    }

    #[test]
    fn ranking_refreshes_after_launch_or_catalog_change() {
        let mut d = Dashboard::default();
        d.record("2");
        d.record("1");
        d.update_ranking(&[]);
        d.invalidate_catalog();
        let catalog = [DbGame {
            id: "1".into(),
            name: "Alpha".into(),
            exe: String::new(),
        }];
        d.update_ranking(&catalog);
        assert_eq!(d.ranking.as_ref().unwrap()[0].0, "Alpha");
        d.record("2");
        d.update_ranking(&catalog);
        assert_eq!(d.ranking.unwrap()[0].1, 2);
    }

    #[test]
    fn catalog_words_can_match_title_and_executable_in_any_order() {
        assert!(game_matches_query(
            "Space Arena 2",
            "launcher64.exe",
            "arena  space"
        ));
        assert!(game_matches_query(
            "Space Arena 2",
            "launcher64.exe",
            "launcher space 2"
        ));
        assert!(!game_matches_query(
            "Space Arena 2",
            "launcher64.exe",
            "space 64"
        ));
        assert!(!game_matches_query(
            "Space Arena 2",
            "launcher64.exe",
            "arena missing"
        ));
    }

    #[test]
    fn local_counts_reload_and_corruption_is_preserved() {
        let path = std::env::temp_dir().join(format!("activity-{}.json", std::process::id()));
        let mut d = Dashboard::load(&path);
        d.record("123");
        d.record("123");
        d.record("synthetic-private");
        d.since = Some(Instant::now() - Duration::from_secs(62));
        d.tick();
        let d = Dashboard::load(&path);
        assert!(d.uptime() >= 62);
        assert_eq!(d.activity.games[&123], 2);
        assert_eq!(d.activity.days.values().sum::<u64>(), 3);
        assert!(!std::fs::read_to_string(&path)
            .unwrap()
            .contains("synthetic"));
        std::fs::write(&path, b"{").unwrap();
        let mut damaged = Dashboard::load(&path);
        assert!(damaged.error);
        damaged.flush();
        assert_eq!(std::fs::read(&path).unwrap(), b"{");
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn navigation_statistics_and_timer_work_together() {
        let mut a = GameFarmerApp::from_settings(
            AppSettings {
                onboarding_completed: true,
                ..Default::default()
            },
            AutoUpdater::new(),
        );
        let ctx = egui::Context::default();
        a.dashboard.record("42");
        a.interval_minutes = 5;
        a.session
            .start(RunKind::Random, Instant::now() - Duration::from_secs(120));
        assert!((a.countdown().1 - 0.4).abs() < 0.01);
        assert!(a.tray_status().contains("03:00") || a.tray_status().contains("02:59"));
        a.navigate(AppMode::Statistics, &ctx);
        for language in [Language::Ru, Language::En, Language::Uk] {
            a.language = language;
            for width in [440., 1200.] {
                for month in [true, false] {
                    a.dashboard.month = month;
                    let out = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                vec2(width, 720.),
                            )),
                            ..Default::default()
                        },
                        |ctx| a.update_ui(ctx),
                    );
                    assert!(!out.shapes.is_empty());
                    assert_eq!(a.app_mode, AppMode::Statistics);
                }
            }
        }
        a.navigate(AppMode::Settings, &ctx);
        assert_eq!(a.prev_mode, AppMode::Statistics);
        assert_eq!(a.session.kind(), Some(RunKind::Random));
    }
    #[test]
    fn sidebar_uses_panel_opacity_and_active_accent_in_both_layouts() {
        let mut app = GameFarmerApp::from_settings(AppSettings::default(), AutoUpdater::new());
        let ctx = egui::Context::default();
        for expanded in [true, false] {
            for opacity in [45, 100] {
                app.options = serde_json::from_value(serde_json::json!({
                    "accent": 2, "opacity": opacity, "sidebar_expanded": expanded
                }))
                .unwrap();
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            vec2(1200., 720.),
                        )),
                        ..Default::default()
                    },
                    |ctx| app.sidebar(ctx, &get_i18n(Language::En)),
                );
                let fills: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::Shape::Rect(rect) => Some(rect.fill),
                        _ => None,
                    })
                    .collect();
                assert!(fills.contains(&app.options.panel_color()));
                assert!(fills.contains(&app.options.accent_color()));
            }
        }
    }

    #[test]
    fn sidebar_click_opens_statistics() {
        let mut app = GameFarmerApp::from_settings(
            AppSettings {
                onboarding_completed: true,
                ..Default::default()
            },
            AutoUpdater::new(),
        );
        let ctx = egui::Context::default();
        let t = get_i18n(Language::En);
        let mut pos = None;
        for pressed in [None, Some(true), Some(false)] {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(1200., 720.),
                )),
                ..Default::default()
            };
            if let Some(pressed) = pressed {
                let pos = pos.expect("visible Statistics label");
                input.events = vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ];
            }
            let out = ctx.run(input, |ctx| {
                app.language = Language::En;
                app.sidebar(ctx, &t)
            });
            for shape in out.shapes {
                if let egui::Shape::Text(text) = shape.shape {
                    if text.galley.text() == "STATISTICS" {
                        pos = Some(text.pos + vec2(4., 4.));
                    }
                }
            }
        }
        assert_eq!(app.app_mode, AppMode::Statistics);
    }
}
