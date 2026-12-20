use std::collections::HashSet;
use std::path::Path;
use eframe::egui::{self, Color32, RichText, Rounding, Stroke, Vec2};
use crate::{
    anti_pause, game_matches_query, get_i18n, quest_api::{self, QuestProgressUnit, QuestTaskKind}, theme, updater::UpdateStatus,
    AppMode, RunKind, GameFarmerApp, GameSortMode, GameViewMode, I18n, Language, OperatingMode, QuestFilter, UiScale,
};

impl GameFarmerApp {
    /// Главная точка рендеринга интерфейса в стиле ArtCraft Dark Swiss.
    pub(crate) fn render_artcraft_ui(&mut self, ctx: &egui::Context) {
        self.icon_cache.poll(ctx);
        theme::handle_frameless_resize(ctx);

        if !self.operating_mode.quests_tab_visible() {
            if self.app_mode == AppMode::Quests {
                self.app_mode = AppMode::SingleGame;
            }
            if self.prev_mode == AppMode::Quests {
                self.prev_mode = AppMode::SingleGame;
            }
        }

        ctx.set_pixels_per_point(self.ui_scale.factor());
        let t = get_i18n(self.language);

        let (ctrl_f, esc_pressed) = ctx.input(|i| {
            (
                i.modifiers.command && i.key_pressed(egui::Key::F),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if ctrl_f && self.app_mode == AppMode::Settings {
            self.focus_settings_search();
        } else if ctrl_f {
            self.app_mode = AppMode::SingleGame;
            self.focus_search_requested = true;
        } else if esc_pressed {
            if self.show_add_game_modal {
                self.show_add_game_modal = false;
            } else if self.show_onboarding_modal && self.onboarding_completed {
                self.show_onboarding_modal = false;
            } else if self.app_mode == AppMode::SingleGame && !self.search_query.is_empty() {
                self.search_query.clear();
                self.last_search_query.clear();
            }
        }

        self.render_titlebar(ctx, &t);
        self.render_footer(ctx, &t);
        if self.show_logs_drawer && !self.options.streamer {
            self.render_logs_drawer(ctx, &t);
        }
        if self.session.kind().is_some() && (!self.running_processes.is_empty() || self.active_quest_id.is_some()) {
            let strip_panel = egui::Frame::none()
                .fill(theme::BG_BASE)
                .inner_margin(egui::Margin { left: 16.0, right: 16.0, top: 8.0, bottom: 4.0 });
            egui::TopBottomPanel::bottom("artcraft_active_strip")
                .frame(strip_panel)
                .show(ctx, |ui| {
                    self.render_active_strip(ui, &t);
                });
        }

        // One continuous backdrop for the navigation rail and page.
        let bounds = ctx.available_rect();
        let background = ctx.layer_painter(egui::LayerId::background());
        background.rect_filled(bounds, 0.0, theme::BG_BASE);
        if self.parallax_theme.is_enabled() && !self.options.economy {
            let offset = match self.app_mode {
                AppMode::SingleGame => self.catalog_scroll_y,
                AppMode::RandomBatch => self.random_batch_scroll_y,
                AppMode::Quests => self.quests_scroll_y,
                AppMode::Settings => self.settings_scroll_y,
                AppMode::Statistics => 0.0,
            };
            self.parallax_backdrop.render(self.parallax_theme, ctx, &background, bounds, offset);
        }
        self.sidebar(ctx, &t);
        let central_frame = egui::Frame::none()
            .fill(Color32::TRANSPARENT)
            .inner_margin(egui::Margin::symmetric(16.0, 12.0));

        egui::CentralPanel::default().frame(central_frame).show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 12.0);

            self.options.style_content(ui);
            self.render_update_banner(ui, &t);

            // Полоса навигации и фильтров: [КАТАЛОГ | АВТОФАРМ | КВЕСТЫ] [↻] ...
            if matches!(self.app_mode, AppMode::SingleGame | AppMode::Quests) { self.render_mode_toolbar(ui, &t); }

            match self.app_mode {
                AppMode::SingleGame => self.render_single_game_tab(ui, &t),
                AppMode::RandomBatch => self.render_random_batch_tab(ui, &t),
                AppMode::Quests => self.render_quests_tab(ui, &t),
                AppMode::Statistics => self.statistics_ui(ui),
                AppMode::Settings => self.render_settings_tab(ui, &t),
            }
        });

        if self.show_add_game_modal {
            self.render_add_game_modal(ctx, &t);
        }
        if self.show_onboarding_modal {
            self.render_onboarding_modal(ctx, &t);
        }
        if self.show_phoenix_token_modal {
            self.render_phoenix_token_modal(ctx, &t);
        }

        self.show_alert(ctx);

        // Чёткая 1px рамка по периметру безрамочного окна
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("artcraft_window_border"),
        ))
        .rect_stroke(
            ctx.screen_rect().shrink(0.5),
            Rounding::ZERO,
            Stroke::new(1.0_f32, theme::BORDER_STRONG),
        );
    }

    fn render_titlebar(&mut self, ctx: &egui::Context, t: &I18n) {
        let bar_frame = egui::Frame::none()
            .fill(theme::BG_BASE)
            .inner_margin(egui::Margin::symmetric(16.0, 0.0));

        egui::TopBottomPanel::top("artcraft_titlebar")
            .exact_height(44.0)
            .frame(bar_frame)
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        egui::pos2(panel_rect.min.x - 16.0, panel_rect.max.y),
                        egui::pos2(panel_rect.max.x + 16.0, panel_rect.max.y),
                    ],
                    Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
                );

                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(12.0, 0.0);

                    if self.session.kind().is_some() {
                        let count = self.running_processes.len();
                        let status_text = if count == 1 {
                            t.active_single.to_string()
                        } else {
                            t.active_multi.replace("{}", &count.to_string())
                        };
                        ui.label(
                            RichText::new(format!("● {}", status_text.to_uppercase()))
                                .size(11.0)
                                .strong()
                                .color(theme::ACTIVE_GREEN_TEXT),
                        );
                    }

                    let runtime_badge = match self.discord_client_status.running_kind {
                        Some(anti_pause::DiscordClientRuntime::Phoenix) => {
                            Some(("PHOENIX".to_string(), theme::BANNER_BLUE_BG, theme::BANNER_BLUE_BORDER, theme::TEXT_PRIMARY))
                        }
                        Some(anti_pause::DiscordClientRuntime::Electron) => {
                            Some(("OLD DISCORD".to_string(), theme::BG_INPUT, theme::BORDER_SUBTLE, theme::TEXT_SECONDARY))
                        }
                        None => None,
                    };
                    if let Some((badge_text, bg, border, fg)) = runtime_badge {
                        theme::draw_badge(ui, &badge_text, bg, border, fg);
                    }

                    // Правая часть: Шестерёнка настроек | — □ ✕
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);

                        if draw_window_control_btn(ui, WindowCaptionIcon::Close).clicked() {
                            if self.minimize_to_tray && !self.is_quitting {
                                self.hide_to_tray(ctx);
                            } else {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        }

                        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        let max_icon = if is_max {
                            WindowCaptionIcon::Restore
                        } else {
                            WindowCaptionIcon::Maximize
                        };
                        if draw_window_control_btn(ui, max_icon).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                        }

                        if draw_window_control_btn(ui, WindowCaptionIcon::Minimize).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }

                        draw_v_sep(ui, 42.0);

                        let drag_w = ui.available_width().max(20.0);
                        let (_, drag_resp) =
                            ui.allocate_exact_size(Vec2::new(drag_w, 42.0), egui::Sense::click_and_drag());
                        if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                        if drag_resp.double_clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                        }
                    });
                });
            });
    }

    fn render_footer(&mut self, ctx: &egui::Context, t: &I18n) {
        let footer_frame = egui::Frame::none()
            .fill(theme::BG_FOOTER)
            .inner_margin(egui::Margin::symmetric(14.0, 0.0));

        egui::TopBottomPanel::bottom("artcraft_footer")
            .exact_height(28.0)
            .frame(footer_frame)
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        egui::pos2(rect.min.x - 14.0, rect.min.y),
                        egui::pos2(rect.max.x + 14.0, rect.min.y),
                    ],
                    Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
                );

                ui.horizontal_centered(|ui| {
                    let status = self.tray_status();
                    let footer_status = format!("{} {}    ·    {}", self.all_games.len(), t.footer_games_suffix, status);
                    ui.allocate_ui_with_layout(
                        Vec2::new((ui.available_width() - 220.0).max(40.0), 22.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| { ui.add(egui::Label::new(RichText::new(footer_status).size(11.5).color(theme::TEXT_SECONDARY)).truncate()); },
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let gh_btn = egui::Button::new(
                            RichText::new("GITHUB ↗")
                                .size(11.0)
                                .monospace()
                                .color(theme::TEXT_SECONDARY),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE);
                        if ui.add(gh_btn).clicked() {
                            ctx.open_url(egui::OpenUrl::new_tab(
                                "https://github.com/dimalinau-lab/Discord-Game-Activity-Manager",
                            ));
                        }

                        ui.label(
                            RichText::new(format!("V{}", self.updater.current_version))
                                .size(11.0)
                                .monospace()
                                .color(theme::TEXT_MUTED),
                        );

                        if self.options.streamer {
                            return;
                        }
                        let logs_label = format!(
                            "{} ({})",
                            if self.show_logs_drawer { t.logs_hide } else { t.logs_show },
                            self.logs.len()
                        );
                        let logs_btn = egui::Button::new(
                            RichText::new(logs_label)
                                .size(11.0)
                                .monospace()
                                .color(theme::TEXT_SECONDARY),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE);
                        if ui.add(logs_btn).on_hover_text(t.logs_tooltip).clicked() {
                            self.show_logs_drawer = !self.show_logs_drawer;
                        }
                    });
                });
            });
    }

    fn render_logs_drawer(&mut self, ctx: &egui::Context, t: &I18n) {
        let drawer_frame = egui::Frame::none()
            .fill(theme::BG_INPUT)
            .inner_margin(egui::Margin::symmetric(14.0, 8.0));

        egui::TopBottomPanel::bottom("artcraft_logs_drawer")
            .exact_height(145.0)
            .frame(drawer_frame)
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        egui::pos2(rect.min.x - 14.0, rect.min.y),
                        egui::pos2(rect.max.x + 14.0, rect.min.y),
                    ],
                    Stroke::new(1.0_f32, theme::BORDER_STRONG),
                );

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t.logs_title)
                            .size(11.0)
                            .strong()
                            .monospace()
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(theme::outline_button(t.btn_hide, theme::TEXT_SECONDARY)).clicked() {
                            self.show_logs_drawer = false;
                        }
                    });
                });
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for line in &self.logs {
                            ui.label(
                                RichText::new(line)
                                    .size(10.5)
                                    .monospace()
                                    .color(theme::TEXT_SECONDARY),
                            );
                        }
                    });
            });
    }

    fn render_update_banner(&mut self, ui: &mut egui::Ui, t: &I18n) {
        match self.updater.status.clone() {
            UpdateStatus::Available { .. } if !self.show_update_banner() => (),
            UpdateStatus::Available { version, changelog, download_url } => {
                let banner = egui::Frame::none()
                    .fill(theme::BANNER_BLUE_BG)
                    .stroke(Stroke::new(1.0_f32, theme::BANNER_BLUE_BORDER))
                    .rounding(Rounding::same(5.0))
                    .inner_margin(egui::Margin::symmetric(12.0, 8.0));

                banner.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let apply_btn = egui::Button::new(
                            RichText::new(t.btn_update_now)
                                .size(10.5)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(theme::ACCENT_BLUE)
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(59, 130, 246)))
                        .rounding(Rounding::same(5.0));

                        if ui.add_sized(Vec2::new(96.0, 26.0), apply_btn).clicked() {
                            self.updater.start_download_and_install(download_url, version.clone());
                            self.add_log(&t.log_update_downloading.replace("{1}", &version));
                        }

                        ui.add_space(6.0);
                        let msg = t.update_available_banner.replace("{}", &version);
                        ui.label(RichText::new(msg).size(12.0).strong().color(Color32::WHITE));

                        if !changelog.is_empty() {
                            let avail = (ui.available_width() - 12.0).max(0.0);
                            if avail > 60.0 {
                                ui.add_sized(
                                    Vec2::new(avail, 20.0),
                                    egui::Label::new(
                                        RichText::new(changelog).size(11.0).color(theme::TEXT_SECONDARY),
                                    )
                                    .truncate(),
                                );
                            }
                        }
                    });
                });
            }
            UpdateStatus::Downloading { version, progress, downloaded, total } => {
                let banner = egui::Frame::none()
                    .fill(theme::BANNER_BLUE_BG)
                    .stroke(Stroke::new(1.0_f32, theme::BANNER_BLUE_BORDER))
                    .rounding(Rounding::same(5.0))
                    .inner_margin(egui::Margin::symmetric(12.0, 8.0));

                banner.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(t.update_available_banner.replace("{}", &version))
                                .size(12.0)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mb_down = downloaded as f64 / 1_048_576.0;
                            let mb_total = total as f64 / 1_048_576.0;
                            let prog_text = t
                                .downloading_progress
                                .replace("{1}", &format!("{:.1}", mb_down))
                                .replace("{2}", &format!("{:.1}", mb_total));
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(prog_text)
                                        .size(10.5)
                                        .color(theme::TEXT_SECONDARY),
                                );
                                ui.add_space(3.0);
                                draw_slim_progress_bar(ui, 180.0, progress, theme::BANNER_BLUE_BORDER, Color32::from_rgb(59, 130, 246));
                            });
                        });
                    });
                });
            }
            UpdateStatus::Installing => {
                let banner = egui::Frame::none()
                    .fill(theme::BANNER_BLUE_BG)
                    .stroke(Stroke::new(1.0_f32, theme::BANNER_BLUE_BORDER))
                    .rounding(Rounding::same(5.0))
                    .inner_margin(egui::Margin::symmetric(12.0, 8.0));
                banner.show(ui, |ui| {
                    ui.label(
                        RichText::new(t.installing_update)
                            .size(12.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                });
            }
            _ => {}
        }
    }

    fn render_active_strip(&mut self, ui: &mut egui::Ui, t: &I18n) {
        let active_frame = egui::Frame::none()
            .fill(theme::BG_SURFACE)
            .stroke(Stroke::new(1.0_f32, theme::ACTIVE_GREEN_BORDER))
            .rounding(Rounding::same(5.0))
            .inner_margin(egui::Margin::symmetric(12.0, 8.0));

        active_frame.show(ui, |ui| {
            let total_secs = (self.interval_minutes as u64) * 60;
            let now = std::time::Instant::now();
            let elapsed_secs = self.session.elapsed(now).as_secs();
            let total_seconds = self.session.total(now).as_secs();
            let progress = if total_secs > 0 {
                (elapsed_secs as f32 / total_secs as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let rem_secs = total_secs.saturating_sub(elapsed_secs);
            let rem_m = rem_secs / 60;
            let rem_s = rem_secs % 60;
            let total_h = total_seconds / 3600;
            let total_m = (total_seconds % 3600) / 60;

            ui.horizontal(|ui| {
                let text_w = (ui.available_width() - 130.0).max(120.0);
                let text_h = if self.active_quest_status.is_some() { 54.0 } else { 36.0 };
                ui.allocate_ui_with_layout(
                    Vec2::new(text_w, text_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if self.running_processes.is_empty() {
                            let active_q_name = self
                                .active_quest_id
                                .as_deref()
                                .and_then(|qid| self.quests_list.iter().find(|q| q.quest_id == qid))
                                .map(|q| q.quest_name.as_str())
                                .unwrap_or(if self.session.kind() == Some(RunKind::Queue) {
                                    t.quest_btn_all_quests
                                } else {
                                    "Discord Quest"
                                });
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("{} {}", t.quest_status_prefix, active_q_name))
                                        .size(12.0)
                                        .strong()
                                        .color(theme::ACTIVE_GREEN_TEXT),
                                )
                                .truncate(),
                            );
                            if let Some(ref exe_lbl) = self.active_quest_exe_label {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(t.active_process_info.replace("{}", exe_lbl))
                                            .size(10.5)
                                            .color(theme::TEXT_SECONDARY),
                                    )
                                    .truncate(),
                                );
                            }
                        } else if self.running_processes.len() == 1 {
                            let proc = &self.running_processes[0];
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("{} {}", t.active_card_title, proc.game.name))
                                        .size(12.0)
                                        .strong()
                                        .color(theme::ACTIVE_GREEN_TEXT),
                                )
                                .truncate(),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!(
                                        "{}, {} {:02}:{:02} {} {} {} ({})",
                                        t.active_process_info.replace("{}", &proc.game.exe_name),
                                        t.active_remaining_word,
                                        rem_m,
                                        rem_s,
                                        t.active_of_word,
                                        self.interval_minutes,
                                        t.min_unit,
                                        t.total_farmed
                                            .replacen("{}", &total_h.to_string(), 1)
                                            .replacen("{}", &total_m.to_string(), 1)
                                    ))
                                    .size(10.5)
                                    .color(theme::TEXT_SECONDARY),
                                )
                                .truncate(),
                            );
                        } else {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(
                                        t.active_multi_discord
                                            .replace("{}", &self.running_processes.len().to_string()),
                                    )
                                    .size(12.0)
                                    .strong()
                                    .color(theme::ACTIVE_GREEN_TEXT),
                                )
                                .truncate(),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!(
                                        "{} {:02}:{:02} {} {} {} ({})",
                                        t.until_rotation,
                                        rem_m,
                                        rem_s,
                                        t.active_of_word,
                                        self.interval_minutes,
                                        t.min_unit,
                                        t.total_farmed
                                            .replacen("{}", &total_h.to_string(), 1)
                                            .replacen("{}", &total_m.to_string(), 1)
                                    ))
                                    .size(10.5)
                                    .color(theme::TEXT_SECONDARY),
                                )
                                .truncate(),
                            );
                        }

                        if let Some(ref q_status) = self.active_quest_status {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("{} {}", t.quest_status_prefix, q_status))
                                        .size(10.5)
                                        .strong()
                                        .color(Color32::from_rgb(130, 225, 255)),
                                )
                                .truncate(),
                            );
                        }
                    },
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let stop_label = t.btn_stop.to_uppercase();
                    let stop_btn = theme::gray_stop_button(&stop_label);
                    if ui.add_sized(Vec2::new(118.0, 28.0), stop_btn).clicked() {
                        self.stop_farming();
                    }
                });
            });

            ui.add_space(5.0);
            draw_slim_progress_bar(
                ui,
                ui.available_width(),
                progress,
                Color32::from_rgb(20, 50, 34),
                theme::ACTIVE_GREEN_TEXT,
            );
        });
    }

    fn render_mode_toolbar(&mut self, ui: &mut egui::Ui, t: &I18n) {
        ui.scope(|ui| {
            ui.spacing_mut().interact_size.y = 28.0;
            ui.spacing_mut().button_padding = Vec2::new(6.0, 0.0);

            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(5.0, 6.0);

                // Кнопка обновления [↻]
                let refresh_btn = theme::outline_button("↻", theme::TEXT_PRIMARY);
                if ui
                    .add_sized(Vec2::new(26.0, 28.0), refresh_btn)
                    .on_hover_text(t.refresh_tooltip)
                    .clicked()
                {
                    self.icon_cache.clear_negative_cache();
                    self.detected_pc_processes = crate::get_running_process_names();
                    self.start_detectable_sync(ui.ctx().clone());
                    if self.operating_mode.allow_api() {
                        self.start_quests_sync(ui.ctx().clone());
                    }
                    self.last_search_query.clear();
                }

                // Кнопка [+ ИГРА] для ручного добавления своей игры
                let add_btn = theme::outline_button(t.add_game_btn_short, theme::TEXT_PRIMARY);
                if ui
                    .add_sized(Vec2::new(64.0, 28.0), add_btn)
                    .on_hover_text(t.add_game_tooltip)
                    .clicked()
                {
                    self.open_add_game_modal();
                }

                if self.app_mode == AppMode::SingleGame {
                    let fav_count = self.favorite_games.len();
                    let fav_text = format!("★ {}", fav_count);
                    let fav_btn = if self.filter_only_favorites {
                        theme::primary_button(ui, &fav_text)
                    } else {
                        theme::outline_button(&fav_text, theme::TEXT_PRIMARY)
                    };
                    if ui
                        .add_sized(Vec2::new(42.0, 28.0), fav_btn)
                        .on_hover_text(t.fav_filter_tooltip)
                        .clicked()
                    {
                        self.filter_only_favorites = !self.filter_only_favorites;
                    }

                    let dur_label = if self.interval_minutes >= 60 && self.interval_minutes.is_multiple_of(60) {
                        format!("{} {}", self.interval_minutes / 60, t.hour_short)
                    } else {
                        format!("{} {}", self.interval_minutes, t.min_short)
                    };
                    egui::ComboBox::from_id_salt("artcraft_duration_combo")
                        .selected_text(RichText::new(dur_label).size(11.0).color(theme::TEXT_PRIMARY))
                        .width(50.0)
                        .height(230.0)
                        .show_ui(ui, |ui| {
                            for (lbl, mins) in [
                                (t.time_2m, 2),
                                (t.time_15m, 15),
                                (t.time_30m, 30),
                                (t.time_1h, 60),
                                (t.time_2h, 120),
                            ] {
                                ui.selectable_value(&mut self.interval_minutes, mins, lbl);
                            }
                            ui.separator();
                            let slider_suffix = format!(" {}", t.min_unit);
                            render_compact_slider(ui, &mut self.interval_minutes, 1..=120, &slider_suffix, 72.0);
                        });

                    let rnd_btn = theme::primary_button(ui, t.btn_random_upper);
                    if ui
                        .add_sized(Vec2::new(76.0, 28.0), rnd_btn)
                        .on_hover_text(t.random_game_tooltip)
                        .clicked()
                        && !self.all_games.is_empty()
                    {
                        let mut rng = rand::thread_rng();
                        let idx = rand::Rng::gen_range(&mut rng, 0..self.all_games.len());
                        let g = self.all_games[idx].clone();
                        self.launch_single_game(g.name, g.exe, g.id);
                    }

                    // Правая часть: Сортировка + Поиск + Вид
                    let combo_w = 104.0;
                    let view_w = 56.0;
                    let gap = ui.spacing().item_spacing.x;
                    if ui.available_size_before_wrap().x < combo_w + view_w + 120.0 + gap * 2.0 {
                        ui.end_row();
                    }
                    let spacer = ui.available_size_before_wrap().x - combo_w - view_w - 220.0 - gap * 4.0;
                    if spacer > 0.0 {
                        ui.add_space(spacer);
                    }

                    let sort_label = match self.options.sort_mode {
                        GameSortMode::NameAsc => t.sort_name_asc,
                        GameSortMode::NameDesc => t.sort_name_desc,
                        GameSortMode::FavoritesFirst => t.sort_fav_first,
                        GameSortMode::DetectableExeFirst => t.sort_exe_first,
                    };
                    egui::ComboBox::from_id_salt("artcraft_sort_combo")
                        .selected_text(RichText::new(sort_label).size(11.0).color(theme::TEXT_PRIMARY))
                        .width(combo_w)
                        .height(220.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.options.sort_mode, GameSortMode::NameAsc, t.sort_name_asc);
                            ui.selectable_value(&mut self.options.sort_mode, GameSortMode::NameDesc, t.sort_name_desc);
                            ui.selectable_value(&mut self.options.sort_mode, GameSortMode::FavoritesFirst, t.sort_fav_first);
                            ui.selectable_value(&mut self.options.sort_mode, GameSortMode::DetectableExeFirst, t.sort_exe_first);
                        });

                    let search_w = (ui.available_size_before_wrap().x - view_w - gap - 4.0).clamp(60.0, 220.0);
                    let (search_rect, _) = ui.allocate_exact_size(Vec2::new(search_w, 28.0), egui::Sense::hover());
                    ui.painter().rect_filled(search_rect, Rounding::same(5.0), ui.visuals().extreme_bg_color);
                    ui.painter().rect_stroke(search_rect, Rounding::same(5.0), Stroke::new(theme::BTN_STROKE_W, theme::BORDER_STRONG));
                    let search_inner = search_rect.shrink2(Vec2::new(8.0, 4.0));
                    let clear_w = 18.0;
                    let has_query = !self.search_query.is_empty();
                    let text_rect = if has_query {
                        egui::Rect::from_min_max(
                            search_inner.min,
                            egui::pos2((search_inner.max.x - clear_w - 4.0).max(search_inner.min.x + 20.0), search_inner.max.y),
                        )
                    } else {
                        search_inner
                    };

                    let mut text_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(text_rect)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    text_ui.set_clip_rect(text_rect);
                    let search_resp = text_ui.add(
                        egui::TextEdit::singleline(&mut self.search_query)
                            .hint_text(t.search_placeholder)
                            .frame(false)
                            .desired_width(text_rect.width()),
                    );
                    if std::mem::take(&mut self.focus_search_requested) {
                        search_resp.request_focus();
                    }

                    if has_query {
                        let clear_rect = egui::Rect::from_center_size(
                            egui::pos2(search_inner.max.x - clear_w * 0.5, search_inner.center().y),
                            Vec2::splat(clear_w),
                        );
                        let mut clear_ui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(clear_rect)
                                .layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight)),
                        );
                        clear_ui.spacing_mut().button_padding = Vec2::ZERO;
                        let x_btn = egui::Button::new(
                            RichText::new("✕").size(11.0).color(theme::TEXT_MUTED),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE);
                        if clear_ui.add_sized(Vec2::splat(clear_w), x_btn).clicked() {
                            self.search_query.clear();
                        }
                    }

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        if draw_view_toggle_btn(ui, true, self.options.view_mode == GameViewMode::Grid).clicked() {
                            self.options.view_mode = GameViewMode::Grid;
                        }
                        if draw_view_toggle_btn(ui, false, self.options.view_mode == GameViewMode::List).clicked() {
                            self.options.view_mode = GameViewMode::List;
                        }
                    });
                }
            });
        });
    }

    fn render_single_game_tab(&mut self, ui: &mut egui::Ui, t: &I18n) {

        // Обновление кэша фильтра и сортировки (сетка начинается сразу под тулбаром, как в ArtCraft)
        let clean_query = self.search_query.trim().to_lowercase();
        let sort_tag = match self.options.sort_mode {
            GameSortMode::NameAsc => 0,
            GameSortMode::NameDesc => 1,
            GameSortMode::FavoritesFirst => 2,
            GameSortMode::DetectableExeFirst => 3,
        };
        let filter_state_key = format!(
            "{}:{}:{}:{}",
            clean_query,
            self.filter_only_favorites,
            sort_tag,
            self.favorite_games.len()
        );
        let is_default_unfiltered = clean_query.is_empty()
            && !self.filter_only_favorites
            && self.options.sort_mode == GameSortMode::NameAsc;

        let reset_scroll = filter_state_key != self.last_search_query && !self.last_search_query.is_empty();
        let catalog_scroll = |id: &str| {
            let scroll = egui::ScrollArea::vertical().id_salt(id);
            if reset_scroll { scroll.vertical_scroll_offset(0.0) } else { scroll }
        };
        if filter_state_key != self.last_search_query {
            self.last_search_query = filter_state_key;
            if is_default_unfiltered {
                self.filtered_indices.clear();
            } else {
                let mut indices: Vec<usize> = self
                    .all_games
                    .iter()
                    .enumerate()
                    .filter(|(_, g)| {
                        if self.filter_only_favorites && !self.favorite_games.contains(&g.name) {
                            return false;
                        }
                        if clean_query.is_empty() {
                            return true;
                        }
                        if !g.id.is_empty() && g.id == clean_query {
                            return true;
                        }
                        game_matches_query(&g.name, &g.exe, &clean_query)
                    })
                    .map(|(i, _)| i)
                    .collect();

                match self.options.sort_mode {
                    GameSortMode::NameAsc => {}
                    GameSortMode::NameDesc => indices.reverse(),
                    GameSortMode::FavoritesFirst => {
                        indices.sort_by_key(|&i| !self.favorite_games.contains(&self.all_games[i].name));
                    }
                    GameSortMode::DetectableExeFirst => {
                        indices.sort_by_key(|&i| !Self::is_detectable_win_exe(&self.all_games[i].exe));
                    }
                }
                self.filtered_indices = indices;
            }
        }

        let total_items = if is_default_unfiltered {
            self.all_games.len()
        } else {
            self.filtered_indices.len()
        };

        let mut game_to_launch: Option<(String, String, String)> = None;
        let mut fav_to_toggle: Option<String> = None;
        let mut should_stop = false;
        let running_exes: HashSet<String> = self
            .running_processes
            .iter()
            .map(|rp| rp.game.exe_name.to_lowercase())
            .collect();

        if total_items == 0 {
            ui.add_space(24.0);
            let empty_text = if self.filter_only_favorites && self.favorite_games.is_empty() {
                t.fav_empty_msg
            } else {
                t.no_results
            };
            ui.label(
                RichText::new(empty_text)
                    .size(12.5)
                    .color(theme::TEXT_SECONDARY),
            );
            if (!clean_query.is_empty() || self.filter_only_favorites)
                && ui.button(crate::preferences::tr(self.language, ["Сбросить фильтры", "Скинути фільтри", "Clear filters"])).clicked()
            {
                self.search_query.clear();
                self.filter_only_favorites = false;
            }
        } else if self.options.view_mode == GameViewMode::Grid {
            let avail_w = ui.available_width();
            let cols = if avail_w >= 1300.0 {
                4
            } else if avail_w >= 760.0 {
                3
            } else if avail_w >= 480.0 {
                2
            } else {
                1
            };
            let total_rows = total_items.div_ceil(cols);
            let card_h = 158.0;

            ui.scope(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let scroll_out = catalog_scroll("games_grid_scroll")
                    .auto_shrink([false, false])
                    .show_rows(ui, card_h, total_rows, |ui, row_range| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        let full_w = (ui.available_width() - 2.0).max(200.0);
                        let cell_w = (full_w / cols as f32).floor();
                        let mut highlight_borders: Vec<(egui::Rect, Color32)> = Vec::new();

                        for grid_row in row_range {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::ZERO;
                                ui.add_space(1.0);
                                for col in 0..cols {
                                    let item_pos = grid_row * cols + col;
                                    if item_pos >= total_items {
                                        break;
                                    }
                                    let db_idx = if is_default_unfiltered {
                                        item_pos
                                    } else {
                                        self.filtered_indices[item_pos]
                                    };
                                    let game = self.all_games[db_idx].clone();
                                    let is_fav = self.favorite_games.contains(&game.name);
                                    let is_active = if !game.exe.is_empty() {
                                        running_exes.contains(&game.exe.to_lowercase())
                                    } else {
                                        self.running_processes.iter().any(|rp| rp.game.name == game.name)
                                    };

                                    self.icon_cache.ensure_requested(&game.id);

                                    render_game_grid_card(
                                        ui,
                                        t,
                                        cell_w,
                                        card_h,
                                        &game.name,
                                        &game.exe,
                                        &game.id,
                                        is_fav,
                                        is_active,
                                        self.interval_minutes,
                                        self.parallax_theme,
                                        self.icon_cache.get_texture(&game.id),
                                        self.icon_cache.get_description(&game.id),
                                        &mut game_to_launch,
                                        &mut fav_to_toggle,
                                        &mut should_stop,
                                        &mut highlight_borders,
                                    );
                                }
                            });
                        }

                        // Рисуем рамки активных/наведённых карточек поверх соседних границ
                        let painter = ui.painter();
                        for (rect, color) in highlight_borders {
                            painter.rect_stroke(rect, Rounding::ZERO, Stroke::new(1.0_f32, color));
                        }
                    });
                self.catalog_scroll_y = scroll_out.state.offset.y;
            });
        } else {
            let row_h = 44.0;
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let scroll_out = catalog_scroll("games_list_scroll")
                    .auto_shrink([false, false])
                    .show_rows(ui, row_h, total_items, |ui, row_range| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        let full_w = ui.available_width() - 2.0;

                        for item_pos in row_range {
                            let db_idx = if is_default_unfiltered {
                                item_pos
                            } else {
                                self.filtered_indices[item_pos]
                            };
                            let game = self.all_games[db_idx].clone();
                            let is_fav = self.favorite_games.contains(&game.name);
                            let is_active = if !game.exe.is_empty() {
                                running_exes.contains(&game.exe.to_lowercase())
                            } else {
                                self.running_processes.iter().any(|rp| rp.game.name == game.name)
                            };

                            self.icon_cache.ensure_requested(&game.id);

                            render_game_list_row(
                                ui,
                                t,
                                full_w,
                                row_h,
                                item_pos,
                                &game.name,
                                &game.exe,
                                &game.id,
                                is_fav,
                                is_active,
                                self.interval_minutes,
                                self.parallax_theme,
                                self.icon_cache.get_texture(&game.id),
                                &mut game_to_launch,
                                &mut fav_to_toggle,
                                &mut should_stop,
                            );
                        }
                    });
                self.catalog_scroll_y = scroll_out.state.offset.y;
            });
        }

        if let Some(game_name) = fav_to_toggle {
            if self.favorite_games.contains(&game_name) {
                self.favorite_games.remove(&game_name);
                self.add_log(&t.log_fav_removed.replace("{1}", &game_name));
            } else {
                self.favorite_games.insert(game_name.clone());
                self.add_log(&t.log_fav_added.replace("{1}", &game_name));
            }
            self.last_search_query.clear();
        }
        if should_stop {
            self.stop_farming();
        }
        if let Some((name, exe, id)) = game_to_launch {
            self.launch_single_game(name, exe, id);
        }
    }

    pub(crate) fn rotation_controls(&mut self, ui: &mut egui::Ui, t: &I18n) {
        use crate::preferences::tr;
        let l = self.language;
        let active = self.session.kind() == Some(RunKind::Random);
        let accent = self.options.accent_color();
        let count = self.favorite_games.len();
        let empty = self.random_only_favorites && count == 0;
        ui.spacing_mut().item_spacing = Vec2::new(10., 8.);
        ui.horizontal_wrapped(|ui| {
            ui.heading(
                RichText::new(t.random_title)
                    .size(21.)
                    .strong()
                    .color(Color32::WHITE),
            );
            let (state, color) = if active {
                (
                    tr(l, ["Ротация активна", "Ротація активна", "Running"]),
                    accent,
                )
            } else {
                (
                    tr(l, ["Остановлено", "Зупинено", "Stopped"]),
                    theme::TEXT_SECONDARY,
                )
            };
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.), egui::Sense::hover());
            ui.painter().circle_filled(dot.center(), 3.5, color);
            ui.colored_label(color, state);
        });
        ui.label(
            RichText::new(
                t.random_desc
                    .replace("{}", &self.interval_minutes.to_string()),
            )
            .size(12.)
            .color(theme::TEXT_SECONDARY),
        );
        ui.add_space(9.);
        ui.label(
            RichText::new(t.fav_pool_upper)
                .size(11.)
                .strong()
                .color(theme::TEXT_SECONDARY),
        );
        let w = ui.available_width();
        let width = if w < 360. { w } else { (w - 10.) / 2. };
        ui.horizontal_wrapped(|ui| {
            for (fav, label) in [
                (false, t.fav_mode_all.to_string()),
                (true, format!("★  {}  ·  {}", t.fav_mode_only, count)),
            ] {
                let button = if self.random_only_favorites == fav {
                    theme::primary_button(ui, &label)
                } else {
                    theme::outline_button(&label, theme::TEXT_SECONDARY)
                };
                if ui
                    .add_enabled(
                        !fav || count > 0,
                        button.min_size(Vec2::new(width, 34.)).rounding(5.),
                    )
                    .on_disabled_hover_text(t.fav_empty_msg)
                    .clicked()
                {
                    self.random_only_favorites = fav;
                }
            }
        });
        if empty {
            ui.colored_label(theme::BADGE_AMBER_TEXT, t.fav_empty_msg);
        }
        ui.add_space(6.);
        let mut section = |ui: &mut egui::Ui, interval: bool| {
            egui::Frame::none()
                .fill(ui.visuals().faint_bg_color)
                .rounding(7.)
                .inner_margin(12.)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(if interval {
                            t.rotation_interval_upper
                        } else {
                            t.batch_size_upper
                        })
                        .strong()
                        .size(10.5)
                        .color(theme::TEXT_SECONDARY),
                    );
                    let sw = (ui.available_width() - 92.).max(45.);
                    if interval {
                        render_compact_slider(
                            ui,
                            &mut self.interval_minutes,
                            1..=20,
                            &format!(" {}", t.min_unit),
                            sw,
                        );
                    } else {
                        render_compact_slider(ui, &mut self.batch_size, 1..=16, "", sw);
                    }
                    let values: &[u32] = if interval {
                        &[5, 10, 15, 20]
                    } else {
                        &[4, 6, 8, 12, 16]
                    };
                    let bw = ((ui.available_width() + 5.) / values.len() as f32 - 5.).floor();
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.;
                        for &v in values {
                            let chosen = if interval {
                                self.interval_minutes == v
                            } else {
                                self.batch_size == v as usize
                            };
                            let label = v.to_string();
                            let button = if chosen {
                                theme::primary_button(ui, &label)
                            } else {
                                theme::outline_button(&label, theme::TEXT_SECONDARY)
                            };
                            if ui
                                .add_sized([bw, 28.], button.rounding(4.))
                                .clicked()
                            {
                                if interval {
                                    self.interval_minutes = v;
                                } else {
                                    self.batch_size = v as usize;
                                }
                            }
                        }
                    });
                });
        };
        if w >= 530. {
            ui.columns(2, |cols| {
                section(&mut cols[0], true);
                section(&mut cols[1], false);
            });
        } else {
            section(ui, true);
            section(ui, false);
        }
        if self.interval_minutes < 6 {
            ui.colored_label(
                theme::BADGE_AMBER_TEXT,
                tr(
                    l,
                    [
                        "Рекомендуемый интервал — 10–15 мин.",
                        "Рекомендований інтервал — 10–15 хв.",
                        "Recommended interval is 10–15 min.",
                    ],
                ),
            );
        }
        ui.add_space(6.);
        ui.horizontal_wrapped(|ui| {
            let title = if active {
                t.btn_change_random
            } else {
                t.btn_start_random
            };
            let width = if active && w > 340. { w - 130. } else { w };
            if ui
                .add_enabled(
                    !empty,
                    theme::primary_button(ui, title)
                        .min_size(Vec2::new(width, 39.))
                        .rounding(6.),
                )
                .clicked()
            {
                self.launch_random_batch();
            }
            if active
                && ui
                    .add_sized(
                        [120., 39.],
                        theme::gray_stop_button(t.btn_stop).rounding(6.),
                    )
                    .clicked()
            {
                self.stop_farming();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(
                    t.farmed_count
                        .replace("{}", &self.farmed_history_names.len().to_string()),
                )
                .color(accent)
                .size(12.),
            );
            if !self.farmed_history_names.is_empty()
                && ui.small_button(t.btn_reset_farmed).clicked()
            {
                self.farmed_history_names.clear();
                self.add_log(t.log_history_reset);
            }
        });
    }

    fn render_random_batch_tab(&mut self, ui: &mut egui::Ui, t: &I18n) {

        let scroll_out = egui::ScrollArea::vertical()
            .id_salt("random_batch_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(648.0));
                egui::Frame::none()
                    .fill(self.options.panel_color())
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .rounding(10.0)
                    .inner_margin(18.0)
                    .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.rotation_controls(ui, t);
                    self.rotation_progress(ui);

                    // 5. Активная сетка процессов
                    if self.session.kind() == Some(RunKind::Random) && !self.running_processes.is_empty() {
                        draw_h_divider(ui);

                        let avail_w = ui.available_width();
                        let cols = if avail_w >= 720.0 { 3 } else if avail_w >= 460.0 { 2 } else { 1 };
                        let gap = 8.0_f32;
                        let cell_w = ((avail_w - gap * (cols - 1) as f32) / cols as f32)
                            .floor()
                            .max(180.0);
                        let card_h = 56.0_f32;
                        let replace_label = t.btn_replace_game.to_uppercase();
                        let mut game_to_replace: Option<usize> = None;

                        ui.scope(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::splat(gap);
                            for row in (0..self.running_processes.len()).step_by(cols) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(gap, 0.0);
                                    for c in 0..cols {
                                        let idx = row + c;
                                        if idx >= self.running_processes.len() {
                                            break;
                                        }
                                        let rp_name = self.running_processes[idx].game.name.clone();
                                        let rp_id = self.running_processes[idx].game.app_id.clone();
                                        let is_ipc_live = idx == self.current_ipc_index;

                                        self.icon_cache.ensure_requested(&rp_id);
                                        let icon_tex = self.icon_cache.get_texture(&rp_id);

                                        if render_active_batch_card(
                                            ui,
                                            cell_w,
                                            card_h,
                                            &rp_name,
                                            is_ipc_live,
                                            t.broadcasting_badge,
                                            t.running_badge,
                                            &replace_label,
                                            self.parallax_theme,
                                            icon_tex,
                                        ) {
                                            game_to_replace = Some(idx);
                                        }
                                    }
                                });
                            }
                        });

                        if let Some(replace_idx) = game_to_replace {
                            self.replace_batch_game(replace_idx);
                        }
                    }
                });
            });
        self.random_batch_scroll_y = scroll_out.state.offset.y;
    }

    fn render_quests_tab(&mut self, ui: &mut egui::Ui, t: &I18n) {

        let mut quest_to_enroll: Option<String> = None;
        let mut quest_to_launch: Option<(crate::quest_api::DiscordQuestItem, bool)> = None;
        let mut quest_to_pick_exe: Option<(String, String)> = None;
        let mut open_discord_link: Option<String> = None;
        let mut launch_all_quests = false;
        let mut dismiss_rewards_banner = false;
        let mut should_stop = false;

        let panel_fill = self.options.panel_color();
        let card_fill = self.options.nested_color(self.parallax_theme.quest_card_fill());

        let scroll_out = egui::ScrollArea::vertical()
            .id_salt("quests_tab_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let panel_frame = egui::Frame::none()
                    .fill(panel_fill)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .rounding(Rounding::same(5.0))
                    .inner_margin(egui::Margin::symmetric(18.0, 16.0));

                panel_frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(t.quests_title)
                                .size(13.0)
                                .strong()
                                .color(Color32::WHITE),
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if !self.operating_mode.allow_api() {
                                theme::draw_badge(
                                    ui,
                                    t.quests_safe_badge,
                                    theme::BG_INPUT,
                                    theme::ACTIVE_GREEN_BORDER,
                                    theme::ACTIVE_GREEN_TEXT,
                                );
                            } else if self.discord_token.is_some() {
                                theme::draw_badge(
                                    ui,
                                    t.quests_token_ok,
                                    theme::BG_INPUT,
                                    theme::ACTIVE_GREEN_BORDER,
                                    theme::ACTIVE_GREEN_TEXT,
                                );
                            } else {
                                theme::draw_badge(
                                    ui,
                                    t.quests_token_missing,
                                    theme::BADGE_AMBER_BG,
                                    theme::BADGE_AMBER_BORDER,
                                    theme::BADGE_AMBER_TEXT,
                                );
                            }
                        });
                    });

                    draw_h_divider(ui);

                    if let Some(ref summary) = self.quest_rewards_banner {
                        let has_completed = !summary.completed_quests.is_empty();
                        let banner_frame = egui::Frame::none()
                            .fill(if has_completed {
                                Color32::from_rgb(10, 26, 20)
                            } else {
                                theme::BADGE_AMBER_BG
                            })
                            .stroke(Stroke::new(
                                1.2_f32,
                                if has_completed {
                                    theme::ACTIVE_GREEN_BORDER
                                } else {
                                    theme::BADGE_AMBER_BORDER
                                },
                            ))
                            .rounding(Rounding::same(5.0))
                            .inner_margin(egui::Margin::symmetric(14.0, 12.0));
                        banner_frame.show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let header_txt = if has_completed {
                                    t.quest_rewards_banner_title.to_string()
                                } else {
                                    t.quest_rewards_skipped_note
                                        .replace("{1}", &summary.skipped_quests.len().to_string())
                                };
                                ui.label(
                                    RichText::new(header_txt)
                                        .size(12.5)
                                        .strong()
                                        .color(if has_completed {
                                            theme::ACTIVE_GREEN_TEXT
                                        } else {
                                            theme::BADGE_AMBER_TEXT
                                        }),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui
                                        .add(theme::outline_button(
                                            t.quest_rewards_dismiss,
                                            theme::TEXT_SECONDARY,
                                        ))
                                        .clicked()
                                    {
                                        dismiss_rewards_banner = true;
                                    }
                                });
                            });
                            if has_completed {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(
                                        t.quest_rewards_banner_sub
                                            .replace("{1}", &summary.completed_quests.len().to_string()),
                                    )
                                    .size(11.5)
                                    .color(theme::TEXT_PRIMARY),
                                );
                                ui.add_space(4.0);
                                for name in &summary.completed_quests {
                                    ui.label(
                                        RichText::new(format!("• {}", name))
                                            .size(11.0)
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                }
                            }
                            if !summary.skipped_quests.is_empty() {
                                ui.add_space(4.0);
                                if has_completed {
                                    ui.label(
                                        RichText::new(
                                            t.quest_rewards_skipped_note
                                                .replace("{1}", &summary.skipped_quests.len().to_string()),
                                        )
                                        .size(10.5)
                                        .strong()
                                        .color(theme::BADGE_AMBER_TEXT),
                                    );
                                }
                                for (q_name, reason) in &summary.skipped_quests {
                                    ui.label(
                                        RichText::new(format!("• {} — {}", q_name, reason))
                                            .size(10.5)
                                            .color(theme::BADGE_AMBER_TEXT),
                                    );
                                }
                            }
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                                if ui
                                    .add_sized(
                                        Vec2::new(220.0, 30.0),
                                        theme::primary_button(ui, t.quests_open_discord_btn),
                                    )
                                    .clicked()
                                {
                                    open_discord_link = Some("discord://-/quests".to_string());
                                }
                                if ui
                                    .add_sized(
                                        Vec2::new(170.0, 30.0),
                                        theme::outline_button(t.quests_open_web_btn, theme::TEXT_PRIMARY),
                                    )
                                    .clicked()
                                {
                                    ui.ctx()
                                        .open_url(egui::OpenUrl::new_tab("https://discord.com/quest-home"));
                                }
                            });
                        });
                        ui.add_space(10.0);
                    }

                    if !self.operating_mode.allow_api() {
                        ui.label(
                            RichText::new(t.quests_safe_intro)
                                .size(12.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                        ui.add_space(10.0);

                        let step_frame = egui::Frame::none()
                            .fill(card_fill)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                            .rounding(Rounding::same(5.0))
                            .inner_margin(egui::Margin::symmetric(14.0, 12.0));
                        step_frame.show(ui, |ui| {
                            ui.label(
                                RichText::new(t.onboarding_how_title)
                                    .size(10.5)
                                    .strong()
                                    .color(theme::TEXT_MUTED),
                            );
                            ui.add_space(6.0);
                            for step in [t.onboarding_step1, t.onboarding_step2, t.onboarding_step3] {
                                ui.label(RichText::new(step).size(12.0).color(theme::TEXT_PRIMARY));
                                ui.add_space(3.0);
                            }
                        });

                        ui.add_space(12.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                            if ui
                                .add_sized(
                                    Vec2::new(220.0, 32.0),
                                    theme::primary_button(ui, t.quests_open_discord_btn),
                                )
                                .clicked()
                            {
                                open_discord_link = Some("discord://-/quests".to_string());
                            }
                            if ui
                                .add_sized(
                                    Vec2::new(180.0, 32.0),
                                    theme::outline_button(t.quests_open_web_btn, theme::TEXT_PRIMARY),
                                )
                                .clicked()
                            {
                                ui.ctx().open_url(egui::OpenUrl::new_tab("https://discord.com/quest-home"));
                            }
                            if ui
                                .add_sized(
                                    Vec2::new(210.0, 32.0),
                                    theme::outline_button(t.quests_pick_game_btn, theme::TEXT_PRIMARY),
                                )
                                .clicked()
                            {
                                self.app_mode = AppMode::SingleGame;
                            }
                            if ui
                                .add_sized(
                                    Vec2::new(200.0, 32.0),
                                    theme::outline_button(t.quests_add_game_btn, theme::TEXT_PRIMARY),
                                )
                                .clicked()
                            {
                                self.open_add_game_modal();
                            }
                        });
                    } else if self.quests_loading {
                        ui.label(RichText::new(t.quests_loading).size(12.0).color(theme::TEXT_SECONDARY));
                    } else if self.discord_token.is_none() {
                        if self.operating_mode == OperatingMode::PhoenixAdvanced {
                            ui.label(RichText::new(t.quests_phoenix_token_hint).size(12.0).color(theme::BADGE_AMBER_TEXT));
                            ui.add_space(6.0);
                            if ui
                                .add_sized(
                                    Vec2::new(240.0, 30.0),
                                    theme::primary_button(ui, t.phoenix_modal_title),
                                )
                                .clicked()
                            {
                                self.token_status = None;
                                self.mask_private();
                                self.show_phoenix_token_modal = true;
                            }
                        } else {
                            ui.label(RichText::new(t.quests_token_hint).size(12.0).color(theme::BADGE_AMBER_TEXT));
                        }
                    } else if let Some(ref err) = self.quests_error {
                        ui.label(
                            RichText::new(format!("{} {}", t.error_prefix, err))
                                .size(12.0)
                                .color(theme::STOP_RED_BORDER),
                        );
                    } else if self.quests_list.is_empty() {
                        ui.label(RichText::new(t.quests_empty).size(12.0).color(theme::TEXT_SECONDARY));
                    } else {
                        let has_pending_quests = self.quests_list.iter().any(|q| {
                            !q.completed
                                && (q.has_video()
                                    || q.has_runnable_play()
                                    || (q.is_achievement_only() && !q.enrolled))
                        });

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for (filter, label) in [
                                (QuestFilter::All, t.quest_filter_all),
                                (QuestFilter::Available, t.quest_filter_available),
                                (QuestFilter::Video, t.quest_filter_video),
                                (QuestFilter::Play, t.quest_filter_play),
                            ] {
                                let selected = self.quests_filter == filter;
                                let btn = egui::Button::new(
                                    RichText::new(label)
                                        .size(11.0)
                                        .strong()
                                        .color(if selected {
                                            theme::WHITE_BTN_FG
                                        } else {
                                            theme::TEXT_PRIMARY
                                        }),
                                )
                                .fill(if selected {
                                    ui.visuals().hyperlink_color
                                } else {
                                    theme::BG_INPUT
                                })
                                .stroke(Stroke::new(theme::BTN_STROKE_W, theme::BORDER_STRONG))
                                .rounding(Rounding::same(5.0));
                                if ui.add_sized(Vec2::new(76.0, 26.0), btn).clicked() {
                                    self.quests_filter = filter;
                                }
                            }
                            ui.add_space(6.0);
                            ui.checkbox(&mut self.quests_hide_completed, t.quest_hide_completed);

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if self.session.kind() == Some(RunKind::Queue) {
                                    if ui
                                        .add_sized(
                                            Vec2::new(136.0, 26.0),
                                            theme::gray_stop_button(t.btn_stop_card),
                                        )
                                        .clicked()
                                    {
                                        should_stop = true;
                                    }
                                } else if has_pending_quests
                                    && ui
                                        .add(theme::primary_button(ui, t.quest_btn_all_quests))
                                        .clicked()
                                {
                                    launch_all_quests = true;
                                }
                            });
                        });

                        ui.add_space(10.0);

                        let mut shown_count = 0usize;
                        for quest in &self.quests_list {
                            if self.quests_hide_completed && quest.completed {
                                continue;
                            }
                            let matches_filter = match self.quests_filter {
                                QuestFilter::All => true,
                                QuestFilter::Available => !quest.completed,
                                QuestFilter::Video => quest.has_video(),
                                QuestFilter::Play => quest.has_play(),
                            };
                            if !matches_filter {
                                continue;
                            }
                            shown_count += 1;

                            let is_active = self.session.kind().is_some()
                                && self.active_quest_id.as_deref() == Some(quest.quest_id.as_str());
                            let is_enrolling = self.quests_enrolling_id.as_deref()
                                == Some(quest.quest_id.as_str());
                            let is_desktop_play = quest
                                .play_task
                                .as_ref()
                                .is_some_and(|pt| pt.kind == QuestTaskKind::PlayDesktop);
                            let missing_exe = is_desktop_play
                                && !quest.completed
                                && self.resolved_play_exe_for_quest(quest).is_none();

                            if !quest.app_id.is_empty() {
                                self.icon_cache.ensure_requested(&quest.app_id);
                            }
                            let icon_tex = if quest.app_id.is_empty() {
                                None
                            } else {
                                self.icon_cache.get_texture(&quest.app_id)
                            };

                            let card_frame = egui::Frame::none()
                                .fill(card_fill)
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if is_active {
                                        theme::ACTIVE_GREEN_BORDER
                                    } else {
                                        theme::BORDER_SUBTLE
                                    },
                                ))
                                .rounding(Rounding::same(5.0))
                                .inner_margin(egui::Margin::symmetric(12.0, 10.0));

                            card_frame.show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if let Some(tex) = icon_tex {
                                        ui.add(
                                            egui::Image::new(tex)
                                                .fit_to_exact_size(Vec2::splat(40.0))
                                                .rounding(Rounding::same(6.0)),
                                        );
                                    } else {
                                        theme::draw_monogram_icon(ui, 40.0, &quest.game_title);
                                    }

                                    ui.add_space(6.0);
                                    let exe_btn_extra = if missing_exe && quest.enrolled && !is_active {
                                        66.0
                                    } else {
                                        0.0
                                    };
                                    let action_w = if quest.has_video()
                                        && quest.has_runnable_play()
                                        && quest.enrolled
                                        && !quest.completed
                                        && !is_active
                                    {
                                        178.0 + exe_btn_extra
                                    } else {
                                        136.0 + exe_btn_extra
                                    };
                                    let info_w = (ui.available_width() - action_w - 14.0).max(140.0);

                                    ui.allocate_ui_with_layout(
                                        Vec2::new(info_w, 48.0),
                                        egui::Layout::top_down(egui::Align::LEFT),
                                        |ui| {
                                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                                            ui.horizontal(|ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&quest.quest_name)
                                                            .size(13.0)
                                                            .strong()
                                                            .color(Color32::WHITE),
                                                    )
                                                    .truncate(),
                                                );
                                                if quest.has_video() {
                                                    theme::draw_badge(
                                                        ui,
                                                        t.quest_type_video,
                                                        theme::BG_SURFACE,
                                                        theme::ACCENT_BLUE,
                                                        theme::ACCENT_BLUE,
                                                    );
                                                }
                                                if let Some(ref pt) = quest.play_task {
                                                    let kind_label = if pt.kind == QuestTaskKind::StreamDesktop {
                                                        t.quest_type_stream
                                                    } else {
                                                        t.quest_type_play
                                                    };
                                                    theme::draw_badge(
                                                        ui,
                                                        kind_label,
                                                        theme::BG_SURFACE,
                                                        theme::BORDER_STRONG,
                                                        theme::TEXT_SECONDARY,
                                                    );
                                                } else if !quest.has_video() {
                                                    if let Some(ref other_lbl) = quest.other_task_label {
                                                        theme::draw_badge(
                                                            ui,
                                                            other_lbl,
                                                            theme::BADGE_AMBER_BG,
                                                            theme::BADGE_AMBER_BORDER,
                                                            theme::BADGE_AMBER_TEXT,
                                                        );
                                                    }
                                                }
                                                if !quest.reward_name.is_empty() {
                                                    theme::draw_badge(
                                                        ui,
                                                        &quest.reward_name,
                                                        theme::BANNER_BLUE_BG,
                                                        theme::BANNER_BLUE_BORDER,
                                                        Color32::from_rgb(130, 225, 255),
                                                    );
                                                }
                                                if missing_exe {
                                                    theme::draw_badge(
                                                        ui,
                                                        t.quest_no_exe_hint,
                                                        theme::BADGE_AMBER_BG,
                                                        theme::BADGE_AMBER_BORDER,
                                                        theme::BADGE_AMBER_TEXT,
                                                    );
                                                }
                                            });

                                            let (cur_secs, tgt_secs, prog_unit) =
                                                quest.primary_progress();
                                            let target = tgt_secs.max(1);
                                            let pct = ((cur_secs * 100) / target).min(100);
                                            let sub_line = match prog_unit {
                                                QuestProgressUnit::VideoSeconds => format!(
                                                    "{} · {}/{} s ({}%)",
                                                    quest.game_title,
                                                    cur_secs.min(target),
                                                    target,
                                                    pct
                                                ),
                                                QuestProgressUnit::PlayMinutes => {
                                                    let cur_min = cur_secs / 60;
                                                    let tgt_min = target.div_ceil(60);
                                                    format!(
                                                        "{} · {}/{} {} ({}%)",
                                                        quest.game_title,
                                                        cur_min.min(tgt_min),
                                                        tgt_min,
                                                        t.min_unit,
                                                        pct
                                                    )
                                                }
                                                QuestProgressUnit::Steps => format!(
                                                    "{} · {}/{} ({}%)",
                                                    quest.game_title,
                                                    cur_secs.min(target),
                                                    target,
                                                    pct
                                                ),
                                            };
                                            let sub_resp = ui.label(
                                                RichText::new(sub_line)
                                                    .size(10.5)
                                                    .color(theme::TEXT_SECONDARY),
                                            );
                                            if let Some(ref desc) = quest.task_description {
                                                sub_resp.on_hover_text(desc);
                                            }
                                            draw_slim_progress_bar(
                                                ui,
                                                (info_w - 8.0).max(80.0),
                                                (cur_secs as f32 / target as f32).clamp(0.0, 1.0),
                                                theme::BORDER_SUBTLE,
                                                if quest.completed {
                                                    theme::ACTIVE_GREEN_TEXT
                                                } else {
                                                    theme::ACCENT_BLUE
                                                },
                                            );
                                        },
                                    );

                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if quest.completed {
                                            theme::draw_badge(
                                                ui,
                                                t.quest_badge_done,
                                                theme::BG_SURFACE,
                                                theme::ACTIVE_GREEN_BORDER,
                                                theme::ACTIVE_GREEN_TEXT,
                                            );
                                        } else if !quest.has_video()
                                            && !quest.has_runnable_play()
                                            && !quest.is_achievement()
                                        {
                                            theme::draw_badge(
                                                ui,
                                                t.quest_other_only,
                                                theme::BADGE_AMBER_BG,
                                                theme::BADGE_AMBER_BORDER,
                                                theme::BADGE_AMBER_TEXT,
                                            );
                                        } else if !quest.enrolled {
                                            let lbl = if is_enrolling {
                                                t.quest_badge_enrolling
                                            } else {
                                                t.quest_btn_enroll
                                            };
                                            if ui
                                                .add_enabled(
                                                    !is_enrolling,
                                                    theme::outline_button(lbl, theme::TEXT_PRIMARY),
                                                )
                                                .clicked()
                                            {
                                                quest_to_enroll = Some(quest.quest_id.clone());
                                            }
                                        } else if quest.is_achievement_only() {
                                            let btn = ui
                                                .add_sized(
                                                    Vec2::new(action_w, 28.0),
                                                    theme::primary_button(ui,
                                                        t.quest_btn_open_discord,
                                                    ),
                                                )
                                                .on_hover_text(t.quest_open_discord_tooltip);
                                            if btn.clicked() {
                                                open_discord_link = Some(format!(
                                                    "discord://-/quests/{}",
                                                    quest.quest_id
                                                ));
                                            }
                                        } else if is_active {
                                            if ui
                                                .add_sized(
                                                    Vec2::new(action_w, 28.0),
                                                    theme::gray_stop_button(t.btn_stop_card),
                                                )
                                                .clicked()
                                            {
                                                should_stop = true;
                                            }
                                        } else if quest.has_video() && quest.has_runnable_play() {
                                            if ui
                                                .add_sized(
                                                    Vec2::new(86.0, 28.0),
                                                    theme::primary_button(ui, t.quest_btn_play),
                                                )
                                                .clicked()
                                            {
                                                quest_to_launch = Some((quest.clone(), false));
                                            }
                                            if ui
                                                .add_sized(
                                                    Vec2::new(86.0, 28.0),
                                                    theme::primary_button(ui, t.quest_btn_video),
                                                )
                                                .clicked()
                                            {
                                                quest_to_launch = Some((quest.clone(), true));
                                            }
                                            if missing_exe
                                                && ui
                                                    .add_sized(
                                                        Vec2::new(60.0, 28.0),
                                                        theme::outline_button(
                                                            t.quest_pick_exe_btn,
                                                            theme::BADGE_AMBER_TEXT,
                                                        ),
                                                    )
                                                    .clicked()
                                            {
                                                let aid = quest
                                                    .play_task
                                                    .as_ref()
                                                    .filter(|p| !p.app_id.is_empty())
                                                    .map(|p| p.app_id.clone())
                                                    .unwrap_or_else(|| quest.app_id.clone());
                                                quest_to_pick_exe =
                                                    Some((quest.game_title.clone(), aid));
                                            }
                                        } else if quest.has_video() {
                                            if ui
                                                .add_sized(
                                                    Vec2::new(action_w, 28.0),
                                                    theme::primary_button(ui, t.quest_btn_video),
                                                )
                                                .clicked()
                                            {
                                                quest_to_launch = Some((quest.clone(), true));
                                            }
                                        } else {
                                            let play_w = if missing_exe { 130.0 } else { action_w };
                                            if ui
                                                .add_sized(
                                                    Vec2::new(play_w, 28.0),
                                                    theme::primary_button(ui, t.quest_btn_play),
                                                )
                                                .clicked()
                                            {
                                                quest_to_launch = Some((quest.clone(), false));
                                            }
                                            if missing_exe
                                                && ui
                                                    .add_sized(
                                                        Vec2::new(60.0, 28.0),
                                                        theme::outline_button(
                                                            t.quest_pick_exe_btn,
                                                            theme::BADGE_AMBER_TEXT,
                                                        ),
                                                    )
                                                    .clicked()
                                            {
                                                let aid = quest
                                                    .play_task
                                                    .as_ref()
                                                    .filter(|p| !p.app_id.is_empty())
                                                    .map(|p| p.app_id.clone())
                                                    .unwrap_or_else(|| quest.app_id.clone());
                                                quest_to_pick_exe =
                                                    Some((quest.game_title.clone(), aid));
                                            }
                                        }
                                    });
                                });
                            });
                            ui.add_space(6.0);
                        }

                        if shown_count == 0 {
                            ui.label(
                                RichText::new(t.quests_empty)
                                    .size(12.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                        }
                    }
                });
            });
        self.quests_scroll_y = scroll_out.state.offset.y;

        if dismiss_rewards_banner {
            self.quest_rewards_banner = None;
        }
        if should_stop {
            self.stop_farming();
        }
        if let Some(qid) = quest_to_enroll {
            self.accept_discord_quest(qid, ui.ctx().clone());
        }
        if launch_all_quests {
            self.launch_all_quests(ui.ctx().clone());
        }
        if let Some((title, aid)) = quest_to_pick_exe {
            self.open_add_game_modal_prefilled(title, aid);
        }
        if let Some((q, run_video)) = quest_to_launch {
            self.launch_discord_quest(q, run_video, ui.ctx().clone());
        }
        if let Some(link) = open_discord_link {
            if let Err(err) = anti_pause::open_discord_deep_link(&link) {
                self.add_log(&err);
            }
        }
    }

    fn render_settings_tab(&mut self, ui: &mut egui::Ui, t: &I18n) {

        self.settings_panel(ui, t);
    }

    pub(crate) fn general_controls(&mut self, ui: &mut egui::Ui, t: &I18n) {
        // 1. Язык
        ui.label(
            RichText::new(t.settings_lang.to_uppercase())
                .size(11.0)
                .strong()
                .color(self.options.secondary_text()),
        );
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for (lang, label) in [
                (Language::Ru, "RU · РУССКИЙ"),
                (Language::Uk, "UA · УКРАЇНСЬКА"),
                (Language::En, "EN · ENGLISH"),
            ] {
                let is_cur = self.language == lang;
                let btn = if is_cur {
                    theme::primary_button(ui, label)
                } else {
                    theme::outline_button(label, self.options.secondary_text())
                };
                if ui.add_sized(Vec2::new(132.0, 28.0), btn).clicked() {
                    self.language = lang;
                    if let Some(ref tray) = self.tray_manager {
                        tray.set_language(lang);
                    }
                }
            }
        });

        draw_h_divider(ui);
        // 3. Безопасность и поведение
        ui.label(
            RichText::new(t.settings_security.to_uppercase())
                .size(11.0)
                .strong()
                .color(self.options.secondary_text()),
        );
        ui.add_space(6.0);
        ui.checkbox(
            &mut self.exclude_running_pc_games,
            RichText::new(t.protect_pc)
                .size(11.5)
                .color(theme::TEXT_PRIMARY),
        );
        ui.add_space(4.0);
        ui.checkbox(
            &mut self.minimize_to_tray,
            RichText::new(t.minimize_to_tray)
                .size(11.5)
                .color(theme::TEXT_PRIMARY),
        );
        ui.add_space(4.0);
        let mut autostart_checked = self.windows_autostart;
        if ui
            .checkbox(
                &mut autostart_checked,
                RichText::new(t.autostart_windows)
                    .size(11.5)
                    .color(theme::TEXT_PRIMARY),
            )
            .changed()
        {
            match crate::set_windows_autostart_enabled(autostart_checked) {
                Ok(()) => {
                    self.windows_autostart = autostart_checked;
                    self.add_log(if autostart_checked {
                        t.log_autostart_on
                    } else {
                        t.log_autostart_off
                    });
                }
                Err(e) => {
                    self.windows_autostart = crate::is_windows_autostart_enabled();
                    self.add_log(&t.log_autostart_err.replace("{1}", &e));
                }
            }
        }
    }

    pub(crate) fn appearance_controls(&mut self, ui: &mut egui::Ui, t: &I18n) {
        // 2. Масштаб интерфейса
        ui.label(
            RichText::new(t.settings_scale.to_uppercase())
                .size(11.0)
                .strong()
                .color(self.options.secondary_text()),
        );
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for (scale, label) in [
                (UiScale::Normal, t.scale_100),
                (UiScale::Medium, t.scale_115),
                (UiScale::Large, t.scale_130),
                (UiScale::Huge, t.scale_145),
            ] {
                let is_cur = self.ui_scale == scale;
                let btn = if is_cur {
                    theme::primary_button(ui, label)
                } else {
                    theme::outline_button(label, self.options.secondary_text())
                };
                if ui.add_sized(Vec2::new(126.0, 28.0), btn).clicked() {
                    self.ui_scale = scale;
                }
            }
        });

        draw_h_divider(ui);
        ui.label(
            RichText::new(t.settings_parallax_title.to_uppercase())
                .size(11.0)
                .strong()
                .color(self.options.secondary_text()),
        );
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for (ptheme, label, w) in [
                (crate::parallax::ParallaxTheme::Off, t.parallax_off, 80.0),
                (
                    crate::parallax::ParallaxTheme::ObsidianPhoenix,
                    t.parallax_obsidian,
                    152.0,
                ),
                (
                    crate::parallax::ParallaxTheme::ZzzPhoenix,
                    t.parallax_zzz_phoenix,
                    200.0,
                ),
                (
                    crate::parallax::ParallaxTheme::Tsaritsa,
                    t.parallax_tsaritsa,
                    152.0,
                ),
                (
                    crate::parallax::ParallaxTheme::EndfieldKay,
                    t.parallax_endfield_kay,
                    146.0,
                ),
            ] {
                let is_cur = self.parallax_theme == ptheme;
                let btn = if is_cur {
                    theme::primary_button(ui, label)
                } else {
                    theme::outline_button(label, self.options.secondary_text())
                };
                if ui.add_sized(Vec2::new(w, 28.0), btn).clicked() {
                    self.parallax_theme = ptheme;
                }
            }
        });
    }

    pub(crate) fn privacy_controls(&mut self, ui: &mut egui::Ui, t: &I18n) {
        // 4. Режим работы и памятка
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(t.settings_mode_title)
                    .size(11.0)
                    .strong()
                    .color(self.options.secondary_text()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_sized(
                        Vec2::new(220.0, 26.0),
                        theme::outline_button(t.settings_reopen_onboarding, theme::TEXT_PRIMARY),
                    )
                    .clicked()
                {
                    self.show_onboarding_modal = true;
                }
            });
        });
        ui.add_space(6.0);
        for (mode, title, desc) in [
            (
                OperatingMode::ClassicElectron,
                t.mode_classic_title,
                t.mode_classic_desc,
            ),
            (
                OperatingMode::PhoenixNoQuests,
                t.mode_phoenix_safe_title,
                t.mode_phoenix_safe_desc,
            ),
            (
                OperatingMode::PhoenixAdvanced,
                t.mode_phoenix_adv_title,
                t.mode_phoenix_adv_desc,
            ),
        ] {
            let card_id = ui.make_persistent_id(("settings_mode_card", mode as u8));
            if render_mode_card(
                ui,
                card_id,
                self.operating_mode == mode,
                title,
                desc,
                self.parallax_theme,
            ) {
                if mode == OperatingMode::PhoenixAdvanced {
                    self.token_status = None;
                    self.phoenix_verified_ready = false;
                    self.mask_private();
                    self.show_phoenix_token_modal = true;
                } else {
                    self.set_operating_mode(mode, ui.ctx());
                }
            }
            ui.add_space(5.0);
        }

        draw_h_divider(ui);
        // 5. Токен Discord (скрыт в безопасном режиме без вкладки «Квесты»)
        if self.operating_mode.allow_api() {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(t.settings_token_title)
                        .size(11.0)
                        .strong()
                        .color(self.options.secondary_text()),
                );
                ui.add_space(6.0);
                if self.discord_token.is_some() {
                    theme::draw_badge(
                        ui,
                        self.token_badge(t),
                        theme::BG_INPUT,
                        theme::ACTIVE_GREEN_BORDER,
                        theme::ACTIVE_GREEN_TEXT,
                    );
                } else {
                    theme::draw_badge(
                        ui,
                        t.token_missing_badge,
                        theme::BG_INPUT,
                        theme::BORDER_STRONG,
                        theme::TEXT_MUTED,
                    );
                }
            });
            ui.add_space(6.0);
            let token_busy = self.token_action_rx.is_some();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().button_padding = Vec2::new(10.0, 0.0);
                if ui
                    .add_sized(
                        Vec2::new(ui.available_width().min(340.0), 28.0),
                        egui::TextEdit::singleline(&mut self.token_input)
                            .password(!self.token_revealed || self.show_phoenix_token_modal)
                            .font(egui::TextStyle::Monospace)
                            .vertical_align(egui::Align::Center)
                            .hint_text(t.token_input_hint),
                    )
                    .changed()
                {
                    self.token_input.retain(|c| c != '"' && c != '\'');
                }

                self.reveal_control(ui, t);

                let apply_lbl = if token_busy {
                    t.token_checking_btn
                } else {
                    t.token_apply_btn
                };
                if ui
                    .add_enabled(
                        !token_busy,
                        theme::primary_button(ui, apply_lbl).min_size(Vec2::new(120.0, 28.0)),
                    )
                    .clicked()
                {
                    let trimmed = quest_api::normalize_token_input(&self.token_input);
                    if trimmed.is_empty() {
                        self.clear_token_state();
                        self.token_status = Some((true, t.token_cleared_msg.to_string()));
                        self.add_log(t.token_cleared_msg);
                    } else {
                        self.token_status = None;
                        self.token_action_rx =
                            Some(quest_api::spawn_verify_token(trimmed, ui.ctx().clone()));
                    }
                }

                if quest_api::ENABLE_ELECTRON_TOKEN_EXTRACT
                    && self.operating_mode.allow_local_token_extract()
                    && ui
                        .add_enabled(
                            !token_busy,
                            theme::outline_button(t.token_autodetect_btn, theme::TEXT_PRIMARY)
                                .min_size(Vec2::new(145.0, 28.0)),
                        )
                        .clicked()
                {
                    self.token_status = None;
                    self.token_action_rx =
                        Some(quest_api::spawn_auto_detect_token(ui.ctx().clone()));
                }
            });
            if token_busy {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(t.token_checking_status)
                        .size(11.0)
                        .color(theme::BADGE_AMBER_TEXT),
                );
            } else if let Some((ok, status_msg)) = &self.token_status {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(self.redact(status_msg))
                        .size(11.0)
                        .color(if *ok {
                            theme::ACTIVE_GREEN_TEXT
                        } else {
                            theme::STOP_RED_BORDER
                        }),
                );
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new(t.token_storage_hint)
                    .size(10.5)
                    .color(self.options.secondary_text()),
            );

            draw_h_divider(ui);
        }
    }

    pub(crate) fn client_controls(&mut self, ui: &mut egui::Ui, t: &I18n) {
        // 6. Анти-пауза видео Discord и статус клиента (скрывается при активном Phoenix)
        let anti_pause_supported = self.discord_client_status.anti_pause_supported();
        let phoenix_running = self.discord_client_status.running_kind
            == Some(anti_pause::DiscordClientRuntime::Phoenix)
            || (self.discord_client_status.has_phoenix && !self.discord_client_status.has_electron);

        if !(phoenix_running && !anti_pause_supported) {
            let client_label = self
                .discord_client_status
                .format_summary(t.discord_client_not_found);

            ui.label(
                RichText::new(t.antipause_title)
                    .size(11.0)
                    .strong()
                    .color(self.options.secondary_text()),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!("{} {}", t.discord_client_label, client_label))
                    .size(11.0)
                    .color(self.options.secondary_text()),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if !anti_pause_supported {
                    let disabled_btn = theme::gray_stop_button(t.antipause_enable);
                    ui.add_enabled(false, disabled_btn.min_size(Vec2::new(220.0, 28.0)));
                } else if self.anti_pause_active {
                    let off_btn = theme::gray_stop_button(t.antipause_disable);
                    if ui.add_sized(Vec2::new(220.0, 28.0), off_btn).clicked() {
                        match anti_pause::uninstall_anti_pause() {
                            Ok(_) => {
                                self.anti_pause_active = false;
                                self.add_log(t.log_antipause_off);
                            }
                            Err(e) => self.add_log(&format!("Ошибка отключения анти-паузы: {}", e)),
                        }
                    }
                } else if ui
                    .add_sized(
                        Vec2::new(220.0, 28.0),
                        theme::primary_button(ui, t.antipause_enable),
                    )
                    .clicked()
                {
                    match anti_pause::install_anti_pause() {
                        Ok(_) => {
                            self.anti_pause_active = true;
                            self.add_log(t.log_antipause_on);
                        }
                        Err(e) => self.add_log(&format!("Ошибка включения анти-паузы: {}", e)),
                    }
                }

                if ui
                    .add_sized(
                        Vec2::new(175.0, 28.0),
                        theme::outline_button(t.antipause_restart_discord, theme::TEXT_PRIMARY),
                    )
                    .on_hover_text(t.antipause_restart_tooltip)
                    .clicked()
                {
                    match anti_pause::restart_discord() {
                        Ok(_) => {
                            self.add_log(t.log_discord_restarted);
                            self.discord_client_status = anti_pause::detect_discord_client_status();
                            self.ipc_status = self.discord_ipc.status();
                            self.last_discord_status_refresh = std::time::Instant::now();
                        }
                        Err(e) => self.add_log(&format!("{} {}", t.error_prefix, e)),
                    }
                }

                ui.allocate_ui_with_layout(
                    Vec2::new(130.0, 28.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        if !anti_pause_supported {
                            theme::draw_badge(
                                ui,
                                t.badge_electron_only_upper,
                                theme::BADGE_AMBER_BG,
                                theme::BADGE_AMBER_BORDER,
                                theme::BADGE_AMBER_TEXT,
                            );
                        } else if self.anti_pause_active {
                            theme::draw_badge(
                                ui,
                                t.badge_active_upper,
                                theme::BG_INPUT,
                                theme::ACTIVE_GREEN_BORDER,
                                theme::ACTIVE_GREEN_TEXT,
                            );
                        } else {
                            theme::draw_badge(
                                ui,
                                t.badge_disabled_upper,
                                theme::BG_INPUT,
                                theme::BORDER_STRONG,
                                theme::TEXT_MUTED,
                            );
                        }
                    },
                );
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(t.antipause_desc)
                    .size(10.5)
                    .color(self.options.secondary_text()),
            );

            draw_h_divider(ui);
        }
    }

    pub(crate) fn update_controls(&mut self, ui: &mut egui::Ui, t: &I18n) {
        // 5. Обновления
        ui.label(
            RichText::new(t.settings_updates.to_uppercase())
                .size(11.0)
                .strong()
                .color(self.options.secondary_text()),
        );
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_sized(
                    Vec2::new(165.0, 28.0),
                    theme::outline_button(&t.btn_check_updates.to_uppercase(), theme::TEXT_PRIMARY),
                )
                .clicked()
            {
                self.updater.check_github_update();
                self.add_log(t.log_update_checking);
            }

            match &self.updater.status {
                UpdateStatus::Checking => {
                    ui.label(
                        RichText::new(t.checking_github)
                            .size(11.0)
                            .color(theme::BADGE_AMBER_TEXT),
                    );
                }
                UpdateStatus::UpToDate => {
                    ui.label(
                        RichText::new(t.status_up_to_date)
                            .size(11.0)
                            .strong()
                            .color(theme::ACTIVE_GREEN_TEXT),
                    );
                }
                UpdateStatus::Available { version, .. } => {
                    ui.label(
                        RichText::new(t.available_short.replace("{}", version))
                            .size(11.0)
                            .strong()
                            .color(Color32::from_rgb(90, 195, 255)),
                    );
                }
                UpdateStatus::Error(err) => {
                    ui.label(
                        RichText::new(format!("{} {}", t.error_prefix, err))
                            .size(11.0)
                            .color(theme::STOP_RED_BORDER),
                    );
                }
                _ => {}
            }
        });
    }

    fn render_onboarding_modal(&mut self, ctx: &egui::Context, t: &I18n) {
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("onboarding_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                ui.allocate_response(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(
                    screen,
                    Rounding::ZERO,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 200),
                );
            });

        egui::Window::new("onboarding_modal")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(680.0, 560.0))
            .frame(
                egui::Frame::none()
                    .fill(theme::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_STRONG))
                    .rounding(Rounding::same(5.0))
                    .inner_margin(egui::Margin::symmetric(22.0, 18.0)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(t.onboarding_title)
                        .size(15.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new(t.onboarding_subtitle)
                        .size(11.5)
                        .color(theme::TEXT_SECONDARY),
                );
                draw_h_divider(ui);

                egui::ScrollArea::vertical()
                    .max_height(400.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let guide_frame = egui::Frame::none()
                            .fill(theme::BG_INPUT)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                            .rounding(Rounding::same(5.0))
                            .inner_margin(egui::Margin::symmetric(12.0, 10.0));
                        guide_frame.show(ui, |ui| {
                            ui.label(
                                RichText::new(t.onboarding_how_title)
                                    .size(11.0)
                                    .strong()
                                    .color(theme::TEXT_MUTED),
                            );
                            ui.add_space(4.0);
                            for step in [t.onboarding_step1, t.onboarding_step2, t.onboarding_step3] {
                                ui.label(RichText::new(step).size(11.5).color(theme::TEXT_PRIMARY));
                                ui.add_space(2.0);
                            }
                        });

                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(t.onboarding_mode_title)
                                .size(11.0)
                                .strong()
                                .color(theme::TEXT_MUTED),
                        );
                        ui.add_space(6.0);

                        for (mode, title, desc) in [
                            (OperatingMode::ClassicElectron, t.mode_classic_title, t.mode_classic_desc),
                            (OperatingMode::PhoenixNoQuests, t.mode_phoenix_safe_title, t.mode_phoenix_safe_desc),
                            (OperatingMode::PhoenixAdvanced, t.mode_phoenix_adv_title, t.mode_phoenix_adv_desc),
                        ] {
                            let card_id = ui.make_persistent_id(("onboarding_mode_card", mode as u8));
                            if render_mode_card(
                                ui,
                                card_id,
                                self.operating_mode == mode,
                                title,
                                desc,
                                crate::parallax::ParallaxTheme::Off,
                            ) {
                                if mode == OperatingMode::PhoenixAdvanced {
                                    self.token_status = None;
                                    self.phoenix_verified_ready = false;
                                    self.mask_private();
                                    self.show_phoenix_token_modal = true;
                                } else {
                                    self.set_operating_mode(mode, ctx);
                                }
                            }
                            ui.add_space(6.0);
                        }
                    });

                ui.add_space(8.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(12.0, 0.0);
                    if ui
                        .add(
                            theme::primary_button(ui, t.onboarding_continue_btn)
                                .min_size(Vec2::new(180.0, 32.0)),
                        )
                        .clicked()
                    {
                        self.onboarding_completed = true;
                        self.show_onboarding_modal = false;
                        if self.operating_mode.allow_api() && self.quests_list.is_empty() && !self.quests_loading {
                            self.start_quests_sync(ctx.clone());
                        }
                    }
                });
            });
    }

    fn render_phoenix_token_modal(&mut self, ctx: &egui::Context, t: &I18n) {
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("phoenix_token_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                ui.allocate_response(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(
                    screen,
                    Rounding::ZERO,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 210),
                );
            });

        let mut close_modal = false;
        let token_busy = self.token_action_rx.is_some();
        let screen_size = ctx.screen_rect().size();
        let modal_w = (screen_size.x - 40.0).clamp(520.0, 740.0);
        let modal_h = (screen_size.y - 36.0).clamp(430.0, 700.0);
        let slide_titles = [
            t.phoenix_guide_slide1,
            t.phoenix_guide_slide2,
            t.phoenix_guide_slide3,
            t.phoenix_guide_slide4,
        ];
        let cur_idx = self.phoenix_guide_step.min(3);
        let _ = self.ensure_phoenix_guide_texture(ctx, cur_idx);

        egui::Window::new("phoenix_token_modal")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(modal_w, modal_h))
            .frame(
                egui::Frame::none()
                    .fill(theme::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_STRONG))
                    .rounding(Rounding::same(5.0))
                    .inner_margin(egui::Margin::symmetric(22.0, 16.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t.phoenix_modal_title)
                            .size(14.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().button_padding = Vec2::ZERO;
                        if ui
                            .add_enabled(
                                !token_busy,
                                theme::outline_button("✕", theme::TEXT_PRIMARY).min_size(Vec2::new(28.0, 26.0)),
                            )
                            .clicked()
                        {
                            close_modal = true;
                        }
                    });
                });
                draw_h_divider(ui);

                let scroll_h = (modal_h - 175.0).max(200.0);
                egui::ScrollArea::vertical()
                    .max_height(scroll_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let steps_frame = egui::Frame::none()
                            .fill(theme::BG_INPUT)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                            .rounding(Rounding::same(5.0))
                            .inner_margin(egui::Margin::symmetric(12.0, 10.0));
                        steps_frame.show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(t.phoenix_modal_steps_title)
                                        .size(11.0)
                                        .strong()
                                        .color(theme::TEXT_MUTED),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.spacing_mut().button_padding = Vec2::new(10.0, 0.0);
                                    if ui
                                        .add(
                                            theme::outline_button(t.phoenix_modal_open_browser_btn, theme::TEXT_PRIMARY)
                                                .min_size(Vec2::new(190.0, 26.0)),
                                        )
                                        .clicked()
                                    {
                                        ctx.open_url(egui::OpenUrl::new_tab("https://discord.com/app"));
                                    }
                                });
                            });
                            ui.add_space(6.0);
                            for step in [
                                t.phoenix_modal_step1,
                                t.phoenix_modal_step2,
                                t.phoenix_modal_step3,
                                t.phoenix_modal_step4,
                                t.phoenix_modal_step5,
                            ] {
                                ui.label(RichText::new(step).size(11.5).color(theme::TEXT_PRIMARY));
                                ui.add_space(2.0);
                            }
                        });

                        ui.add_space(8.0);

                        // Карусель скриншотов с выровненными кнопками ← / 1..4 / → и зумом по клику
                        let gallery_frame = egui::Frame::none()
                            .fill(theme::BG_INPUT)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                            .rounding(Rounding::same(5.0))
                            .inner_margin(egui::Margin::symmetric(12.0, 10.0));
                        gallery_frame.show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(slide_titles[cur_idx])
                                        .size(10.5)
                                        .strong()
                                        .color(Color32::WHITE),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    ui.spacing_mut().button_padding = Vec2::ZERO;
                                    let btn_sz = Vec2::new(26.0, 24.0);
                                    if ui
                                        .add(theme::outline_button("→", theme::TEXT_PRIMARY).min_size(btn_sz))
                                        .clicked()
                                    {
                                        self.phoenix_guide_step = (cur_idx + 1) % 4;
                                    }
                                    for i in (0..4).rev() {
                                        let is_cur = i == cur_idx;
                                        let lbl = (i + 1).to_string();
                                        let btn = if is_cur {
                                            theme::primary_button(ui, &lbl)
                                        } else {
                                            theme::outline_button(&lbl, theme::TEXT_SECONDARY)
                                        };
                                        if ui.add(btn.min_size(btn_sz)).clicked() {
                                            self.phoenix_guide_step = i;
                                        }
                                    }
                                    if ui
                                        .add(theme::outline_button("←", theme::TEXT_PRIMARY).min_size(btn_sz))
                                        .clicked()
                                    {
                                        self.phoenix_guide_step = (cur_idx + 3) % 4;
                                    }
                                });
                            });
                            ui.add_space(6.0);
                            if let Some(tex) = self.phoenix_guide_textures[cur_idx].as_ref() {
                                let tex_size = tex.size_vec2();
                                let max_w = ui.available_width().min(660.0);
                                let max_h = 195.0;
                                let scale = (max_w / tex_size.x.max(1.0))
                                    .min(max_h / tex_size.y.max(1.0))
                                    .min(1.0);
                                let draw_size = tex_size * scale;
                                ui.vertical_centered(|ui| {
                                    let img_resp = ui
                                        .add(
                                            egui::Image::new((tex.id(), draw_size))
                                                .sense(egui::Sense::click()),
                                        )
                                        .on_hover_text(t.phoenix_guide_zoom_hint);
                                    if img_resp.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if img_resp.clicked() {
                                        self.phoenix_guide_zoomed = true;
                                    }
                                });
                            }
                        });

                        ui.add_space(8.0);

                        let risks_frame = egui::Frame::none()
                            .fill(theme::BADGE_AMBER_BG)
                            .stroke(Stroke::new(1.0_f32, theme::BADGE_AMBER_BORDER))
                            .rounding(Rounding::same(5.0))
                            .inner_margin(egui::Margin::symmetric(12.0, 10.0));
                        risks_frame.show(ui, |ui| {
                            ui.label(
                                RichText::new(t.phoenix_modal_risks_title)
                                    .size(11.0)
                                    .strong()
                                    .color(theme::BADGE_AMBER_TEXT),
                            );
                            ui.add_space(4.0);
                            for risk in [
                                t.phoenix_modal_risk1,
                                t.phoenix_modal_risk2,
                                t.phoenix_modal_risk3,
                            ] {
                                ui.label(RichText::new(risk).size(11.0).color(theme::TEXT_PRIMARY));
                                ui.add_space(2.0);
                            }
                        });
                    });

                ui.add_space(8.0);
                ui.label(
                    RichText::new(t.phoenix_modal_token_lbl)
                        .size(11.0)
                        .color(theme::TEXT_SECONDARY),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.spacing_mut().button_padding = Vec2::new(10.0, 0.0);
                    let input_w = (ui.available_width() - 124.0).max(200.0);
                    let edit_resp = ui.add_sized(
                        Vec2::new(input_w, 28.0),
                        egui::TextEdit::singleline(&mut self.token_input)
                            .password(!self.token_revealed)
                            .font(egui::TextStyle::Monospace)
                            .vertical_align(egui::Align::Center)
                            .hint_text(t.token_input_hint),
                    );
                    if edit_resp.changed() {
                        self.token_input.retain(|c| c != '"' && c != '\'');
                        self.phoenix_verified_ready = false;
                    }
                    self.reveal_control(ui, t);
                });

                ui.add_space(4.0);
                if token_busy {
                    ui.label(
                        RichText::new(t.token_checking_status)
                            .size(11.0)
                            .color(theme::BADGE_AMBER_TEXT),
                    );
                } else if let Some((ok, status_msg)) = &self.token_status {
                    ui.label(
                        RichText::new(self.redact(status_msg))
                            .size(11.0)
                            .strong()
                            .color(if *ok {
                                theme::ACTIVE_GREEN_TEXT
                            } else {
                                theme::STOP_RED_BORDER
                            }),
                    );
                }

                ui.add_space(10.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.spacing_mut().button_padding = Vec2::new(12.0, 0.0);

                    if self.phoenix_verified_ready {
                        if ui
                            .add(
                                theme::primary_button(ui, t.phoenix_modal_done_btn)
                                    .min_size(Vec2::new(150.0, 30.0)),
                            )
                            .clicked()
                        {
                            close_modal = true;
                        }
                    } else {
                        let trimmed = quest_api::normalize_token_input(&self.token_input);
                        let verify_lbl = if token_busy {
                            t.token_checking_btn
                        } else {
                            t.phoenix_modal_verify_enable_btn
                        };
                        if ui
                            .add_enabled(
                                !token_busy && !trimmed.is_empty(),
                                theme::primary_button(ui, verify_lbl).min_size(Vec2::new(190.0, 30.0)),
                            )
                            .clicked()
                        {
                            self.token_status = None;
                            self.phoenix_verified_ready = false;
                            self.pending_phoenix_activate = true;
                            self.token_action_rx = Some(quest_api::spawn_verify_token(
                                trimmed,
                                ctx.clone(),
                            ));
                        }

                        if self.discord_token.is_some()
                            && ui
                            .add_enabled(
                                !token_busy,
                                theme::outline_button(t.phoenix_modal_use_saved_btn, theme::ACTIVE_GREEN_TEXT)
                                    .min_size(Vec2::new(195.0, 30.0)),
                            )
                            .clicked()
                        {
                            self.pending_phoenix_activate = false;
                            self.mask_private();
                            self.show_phoenix_token_modal = false;
                            self.phoenix_guide_zoomed = false;
                            self.set_operating_mode(OperatingMode::PhoenixAdvanced, ctx);
                        }

                        if ui
                            .add_enabled(
                                !token_busy,
                                theme::outline_button(t.phoenix_modal_cancel_btn, theme::TEXT_SECONDARY)
                                    .min_size(Vec2::new(110.0, 30.0)),
                            )
                            .clicked()
                        {
                            close_modal = true;
                        }
                    }
                });
            });

        if self.phoenix_guide_zoomed {
            let z_idx = self.phoenix_guide_step.min(3);
            let _ = self.ensure_phoenix_guide_texture(ctx, z_idx);
            let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            let mut close_zoom = esc;

            egui::Area::new(egui::Id::new("phoenix_guide_zoom_backdrop"))
                .order(egui::Order::Tooltip)
                .fixed_pos(screen.min)
                .show(ctx, |ui| {
                    let bg_resp = ui.allocate_response(screen.size(), egui::Sense::click());
                    ui.painter().rect_filled(
                        screen,
                        Rounding::ZERO,
                        Color32::from_rgba_unmultiplied(0, 0, 0, 230),
                    );
                    if bg_resp.clicked() {
                        close_zoom = true;
                    }
                });

            egui::Window::new("phoenix_guide_zoom_modal")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .order(egui::Order::Tooltip)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .frame(
                    egui::Frame::none()
                        .fill(theme::BG_SURFACE)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER_STRONG))
                        .rounding(Rounding::same(5.0))
                        .inner_margin(egui::Margin::symmetric(16.0, 14.0)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(slide_titles[z_idx])
                                .size(12.0)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.spacing_mut().button_padding = Vec2::ZERO;
                            let z_sz = Vec2::new(28.0, 24.0);
                            if ui
                                .add(theme::outline_button("✕", theme::TEXT_PRIMARY).min_size(z_sz))
                                .clicked()
                            {
                                close_zoom = true;
                            }
                            if ui
                                .add(theme::outline_button("→", theme::TEXT_PRIMARY).min_size(z_sz))
                                .clicked()
                            {
                                self.phoenix_guide_step = (z_idx + 1) % 4;
                            }
                            if ui
                                .add(theme::outline_button("←", theme::TEXT_PRIMARY).min_size(z_sz))
                                .clicked()
                            {
                                self.phoenix_guide_step = (z_idx + 3) % 4;
                            }
                        });
                    });
                    ui.add_space(8.0);
                    if let Some(tex) = self.phoenix_guide_textures[z_idx].as_ref() {
                        let tex_size = tex.size_vec2();
                        let max_w = (screen_size.x - 100.0).max(320.0);
                        let max_h = (screen_size.y - 120.0).max(240.0);
                        let scale = (max_w / tex_size.x.max(1.0))
                            .min(max_h / tex_size.y.max(1.0))
                            .min(1.5);
                        let draw_size = tex_size * scale;
                        ui.image((tex.id(), draw_size));
                    }
                });

            if close_zoom {
                self.phoenix_guide_zoomed = false;
            }
        }

        if close_modal {
            self.pending_phoenix_activate = false;
            self.phoenix_verified_ready = false;
            self.mask_private();
            self.show_phoenix_token_modal = false;
            self.phoenix_guide_zoomed = false;
        }
    }

    fn render_add_game_modal(&mut self, ctx: &egui::Context, t: &I18n) {
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("add_game_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                ui.allocate_response(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(
                    screen,
                    Rounding::ZERO,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 190),
                );
            });

        let mut close_modal = false;
        let mut game_to_delete: Option<(String, String)> = None;

        egui::Window::new("add_game_modal")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(560.0, 450.0))
            .frame(
                egui::Frame::none()
                    .fill(theme::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_STRONG))
                    .rounding(Rounding::same(5.0))
                    .inner_margin(egui::Margin::symmetric(20.0, 16.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t.add_game_title)
                            .size(14.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("✕").clicked() {
                            close_modal = true;
                        }
                    });
                });
                draw_h_divider(ui);

                ui.label(RichText::new(t.add_game_id_lbl).size(11.0).color(theme::TEXT_SECONDARY));
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.add_game_id)
                            .hint_text("1445160676522856458")
                            .desired_width(340.0),
                    );
                    let looking_up = self.add_game_lookup_rx.is_some();
                    if ui
                        .add_enabled(
                            !looking_up && !self.add_game_id.trim().is_empty(),
                            theme::outline_button(t.add_game_lookup_btn, theme::TEXT_PRIMARY),
                        )
                        .clicked()
                    {
                        self.add_game_status = None;
                        self.add_game_lookup_rx = Some(crate::db_sync::spawn_public_app_lookup(
                            self.add_game_id.clone(),
                            ctx.clone(),
                        ));
                    }
                });
                ui.add_space(6.0);

                ui.label(RichText::new(t.add_game_name_lbl).size(11.0).color(theme::TEXT_SECONDARY));
                ui.add(
                    egui::TextEdit::singleline(&mut self.add_game_name)
                        .hint_text("My Quest Game")
                        .desired_width(510.0),
                );
                ui.add_space(6.0);

                ui.label(RichText::new(t.add_game_exe_lbl).size(11.0).color(theme::TEXT_SECONDARY));
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.add_game_exe)
                            .hint_text("game.exe")
                            .desired_width(270.0),
                    );
                    egui::ComboBox::from_id_salt("add_game_proc_picker")
                        .selected_text(
                            RichText::new(t.add_game_pick_proc_lbl)
                                .size(11.0)
                                .color(theme::TEXT_SECONDARY),
                        )
                        .width(230.0)
                        .height(220.0)
                        .show_ui(ui, |ui| {
                            for proc_name in &self.add_game_pc_processes {
                                if ui.selectable_label(false, proc_name).clicked() {
                                    self.add_game_exe = proc_name.clone();
                                    if self.add_game_name.trim().is_empty() {
                                        let stem = proc_name
                                            .strip_suffix(".exe")
                                            .unwrap_or(proc_name);
                                        self.add_game_name = stem.to_string();
                                    }
                                }
                            }
                        });
                });

                if let Some((ok, ref msg)) = self.add_game_status {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(msg)
                            .size(11.0)
                            .color(if ok {
                                theme::ACTIVE_GREEN_TEXT
                            } else {
                                theme::STOP_RED_BORDER
                            }),
                    );
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_sized(
                            Vec2::new(180.0, 30.0),
                            theme::primary_button(ui, t.add_game_save_btn),
                        )
                        .clicked()
                    {
                        match self.add_or_update_custom_game(
                            self.add_game_name.clone(),
                            self.add_game_exe.clone(),
                            self.add_game_id.clone(),
                        ) {
                            Ok(()) => {
                                self.search_query = self.add_game_name.trim().to_string();
                                self.add_game_name.clear();
                                self.add_game_exe.clear();
                                self.add_game_id.clear();
                                self.app_mode = AppMode::SingleGame;
                                close_modal = true;
                            }
                            Err(e) => {
                                self.add_game_status = Some((false, e));
                            }
                        }
                    }

                    if ui
                        .add_sized(
                            Vec2::new(110.0, 30.0),
                            theme::outline_button(t.add_game_cancel_btn, theme::TEXT_SECONDARY),
                        )
                        .clicked()
                    {
                        close_modal = true;
                    }
                });

                if !self.custom_games.is_empty() {
                    draw_h_divider(ui);
                    ui.label(
                        RichText::new(t.add_game_custom_list_title)
                            .size(11.0)
                            .strong()
                            .color(theme::TEXT_MUTED),
                    );
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("custom_games_list_scroll")
                        .max_height(110.0)
                        .show(ui, |ui| {
                            for g in &self.custom_games {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("{} ({})", g.name, g.exe))
                                            .size(11.0)
                                            .color(theme::TEXT_PRIMARY),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui
                                            .add(theme::outline_button(
                                                t.add_game_delete_btn,
                                                theme::STOP_RED_BORDER,
                                            ))
                                            .clicked()
                                        {
                                            game_to_delete = Some((g.name.clone(), g.exe.clone()));
                                        }
                                    });
                                });
                            }
                        });
                }
            });

        if let Some((n, e)) = game_to_delete {
            self.remove_custom_game(&n, &e);
        }
        if close_modal {
            self.show_add_game_modal = false;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_game_grid_card(
    ui: &mut egui::Ui,
    t: &I18n,
    cell_w: f32,
    card_h: f32,
    name: &str,
    exe: &str,
    app_id: &str,
    is_fav: bool,
    is_active: bool,
    interval_minutes: u32,
    parallax_theme: crate::parallax::ParallaxTheme,
    icon_tex: Option<&egui::TextureHandle>,
    rpc_desc: Option<&str>,
    game_to_launch: &mut Option<(String, String, String)>,
    fav_to_toggle: &mut Option<String>,
    should_stop: &mut bool,
    highlight_borders: &mut Vec<(egui::Rect, Color32)>,
) {
    let (card_rect, card_resp) = ui.allocate_exact_size(Vec2::new(cell_w, card_h), egui::Sense::hover());
    let hovered = card_resp.hovered();

    let bg = theme::catalog_fill(ui, parallax_theme.card_surface_colors(hovered));
    let highlight_border = if is_active {
        Some(theme::ACTIVE_GREEN_BORDER)
    } else if hovered {
        Some(Color32::from_rgb(100, 175, 95))
    } else {
        None
    };

    let painter = ui.painter();
    let draw_rect = card_rect.shrink(0.5);
    painter.rect_filled(draw_rect, Rounding::ZERO, bg);
    painter.rect_stroke(draw_rect, Rounding::ZERO, Stroke::new(1.0_f32, theme::BORDER_SUBTLE));
    if let Some(color) = highlight_border {
        highlight_borders.push((draw_rect, color));
    }

    // Верхняя полоса карточки: [цветной .EXE / статус]
    let header_h = 30.0;
    let header_bottom_y = draw_rect.min.y + header_h;
    painter.line_segment(
        [egui::pos2(draw_rect.min.x, header_bottom_y), egui::pos2(draw_rect.max.x, header_bottom_y)],
        Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
    );

    let parent_clip = ui.clip_rect();
    let header_rect = egui::Rect::from_min_max(
        egui::pos2(draw_rect.min.x + 16.0, draw_rect.min.y),
        egui::pos2(draw_rect.max.x - 16.0, header_bottom_y),
    );
    let mut header_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(header_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    header_ui.set_clip_rect(parent_clip.intersect(header_rect.expand(2.0)));
    header_ui.horizontal_centered(|ui| {
        let exe_short = Path::new(exe)
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or(exe)
            .to_uppercase();
        let top_left = if exe_short.is_empty() {
            t.only_ipc_upper.to_string()
        } else {
            exe_short
        };
        let top_color = if is_active {
            theme::ACTIVE_GREEN_TEXT
        } else if exe.is_empty() {
            theme::BADGE_AMBER_TEXT
        } else {
            Color32::from_rgb(56, 189, 248) // Циановый тег как V0.18.1 в ArtCraft
        };
        let left_w = header_rect.width().max(50.0);
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, 20.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.add(
                    egui::Label::new(RichText::new(top_left).size(11.0).monospace().color(top_color))
                        .truncate(),
                );
            },
        );
    });

    // Основное тело карточки с просторными отступами как в ArtCraft
    let body_rect = egui::Rect::from_min_max(
        egui::pos2(draw_rect.min.x + 18.0, header_bottom_y + 14.0),
        egui::pos2(draw_rect.max.x - 18.0, draw_rect.max.y - 14.0),
    );
    let actions_h = 28.0;
    let actions_rect = egui::Rect::from_min_max(
        egui::pos2(body_rect.min.x, body_rect.max.y - actions_h),
        egui::pos2(body_rect.max.x, body_rect.max.y),
    );
    let content_rect = egui::Rect::from_min_max(
        body_rect.min,
        egui::pos2(body_rect.max.x, (actions_rect.min.y - 8.0).max(body_rect.min.y)),
    );

    let mut body_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(content_rect)
            .layout(egui::Layout::top_down(egui::Align::LEFT)),
    );
    body_ui.set_clip_rect(parent_clip.intersect(content_rect.expand(2.0)));
    body_ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);

    body_ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
        // 1. Шапка: 46x46 иконка + крупный заголовок 15.5px + подзаголовок
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(12.0, 0.0);
            if let Some(tex) = icon_tex {
                ui.add(
                    egui::Image::new(tex)
                        .fit_to_exact_size(Vec2::splat(46.0))
                        .rounding(Rounding::same(8.0)),
                );
            } else {
                theme::draw_monogram_icon(ui, 46.0, name);
            }

            let info_w = (content_rect.width() - 58.0).max(50.0);
            ui.allocate_ui_with_layout(
                Vec2::new(info_w, 46.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(name)
                                .size(15.5)
                                .strong()
                                .color(if is_active { theme::ACTIVE_GREEN_TEXT } else { Color32::WHITE }),
                        )
                        .truncate(),
                    );

                    if is_active {
                        theme::draw_badge(ui, t.badge_active_upper, theme::BG_INPUT, theme::ACTIVE_GREEN_BORDER, theme::ACTIVE_GREEN_TEXT);
                    } else {
                        let sub = if exe.is_empty() { "Discord IPC" } else { exe };
                        ui.add(
                            egui::Label::new(RichText::new(sub).size(11.0).color(theme::TEXT_SECONDARY))
                                .truncate(),
                        );
                    }
                },
            );
        });

        // 2. Описание (2 строки как в ArtCraft)
        if let Some(desc) = rpc_desc {
            ui.add_space(12.0);
            ui.add(
                egui::Label::new(RichText::new(desc).size(11.5).color(theme::TEXT_SECONDARY))
                    .wrap(),
            );
        }
    });

    // 3. Нижняя строка действий, прижатая к низу карточки и растянутая на всю ширину тела
    let mut actions_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(actions_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    actions_ui.set_clip_rect(parent_clip.intersect(actions_rect.expand(4.0)));
    actions_ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);

    let star_btn_w = 26.0;
    let btn_gap = 6.0;
    let main_btn_w = (actions_rect.width() - star_btn_w - btn_gap - 1.0).max(80.0);

    if is_active {
        let stop_btn = theme::gray_stop_button(t.btn_stop_card);
        if actions_ui.add_sized(Vec2::new(main_btn_w, 26.0), stop_btn).clicked() {
            *should_stop = true;
        }
    } else {
        let launch_label = if interval_minutes >= 60 && interval_minutes.is_multiple_of(60) {
            t.btn_launch_card_h.replace("{}", &(interval_minutes / 60).to_string())
        } else {
            t.btn_launch_card_m.replace("{}", &interval_minutes.to_string())
        };
        let launch_btn = if is_fav {
            theme::primary_button(ui, &launch_label)
        } else {
            theme::outline_button(&launch_label, theme::TEXT_PRIMARY)
        };
        if actions_ui.add_sized(Vec2::new(main_btn_w, 26.0), launch_btn).clicked() {
            *game_to_launch = Some((name.to_string(), exe.to_string(), app_id.to_string()));
        }
    }

    let star_btn = theme::outline_button(
        if is_fav { "★" } else { "☆" },
        if is_fav { theme::BADGE_AMBER_TEXT } else { theme::TEXT_PRIMARY },
    );
    if actions_ui.add_sized(Vec2::new(star_btn_w, 26.0), star_btn).clicked() {
        *fav_to_toggle = Some(name.to_string());
    }
}

#[allow(clippy::too_many_arguments)]
fn render_game_list_row(
    ui: &mut egui::Ui,
    t: &I18n,
    full_w: f32,
    row_h: f32,
    row_idx: usize,
    name: &str,
    exe: &str,
    app_id: &str,
    is_fav: bool,
    is_active: bool,
    interval_minutes: u32,
    parallax_theme: crate::parallax::ParallaxTheme,
    icon_tex: Option<&egui::TextureHandle>,
    game_to_launch: &mut Option<(String, String, String)>,
    fav_to_toggle: &mut Option<String>,
    should_stop: &mut bool,
) {
    let row_fill = theme::catalog_fill(ui, parallax_theme.card_surface_colors(false));
    let row_frame = egui::Frame::none()
        .fill(row_fill)
        .stroke(Stroke::new(1.0_f32, if is_active { theme::ACTIVE_GREEN_BORDER } else { theme::BORDER_SUBTLE }))
        .rounding(Rounding::ZERO)
        .inner_margin(egui::Margin::symmetric(12.0, 6.0));

    row_frame.show(ui, |ui| {
        ui.set_width(full_w - 24.0);
        ui.set_height(row_h - 14.0);
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 0.0);

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let btn_w = 132.0;
            if is_active {
                let stop_btn = theme::gray_stop_button(t.btn_stop_card);
                if ui.add_sized(Vec2::new(btn_w, 26.0), stop_btn).clicked() {
                    *should_stop = true;
                }
            } else {
                let label = if interval_minutes >= 60 && interval_minutes.is_multiple_of(60) {
                    t.btn_launch_row_h.replace("{}", &(interval_minutes / 60).to_string())
                } else {
                    t.btn_launch_row_m.replace("{}", &interval_minutes.to_string())
                };
                let btn = if is_fav {
                    theme::primary_button(ui, &label)
                } else {
                    theme::outline_button(&label, theme::TEXT_PRIMARY)
                };
                if ui.add_sized(Vec2::new(btn_w, 26.0), btn).clicked() {
                    *game_to_launch = Some((name.to_string(), exe.to_string(), app_id.to_string()));
                }
            }

            let exe_short = Path::new(exe)
                .file_name()
                .and_then(|f| f.to_str())
                .unwrap_or(exe)
                .to_uppercase();
            ui.label(
                RichText::new(if exe_short.is_empty() { "IPC" } else { &exe_short })
                    .size(11.0)
                    .monospace()
                    .color(theme::TEXT_MUTED),
            );

            let left_w = ui.available_width().max(60.0);
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 28.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 0.0);
                    ui.scope(|ui| {
                        ui.spacing_mut().button_padding = Vec2::ZERO;
                        let star_btn = theme::outline_button(
                            if is_fav { "★" } else { "☆" },
                            if is_fav { theme::BADGE_AMBER_TEXT } else { theme::TEXT_SECONDARY },
                        );
                        if ui.add_sized(Vec2::new(26.0, 26.0), star_btn).clicked() {
                            *fav_to_toggle = Some(name.to_string());
                        }
                    });

                    if let Some(tex) = icon_tex {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(Vec2::splat(26.0))
                                .rounding(Rounding::same(4.0)),
                        );
                    } else {
                        theme::draw_monogram_icon(ui, 26.0, name);
                    }

                    ui.label(
                        RichText::new(format!("#{}", row_idx + 1))
                            .size(11.0)
                            .monospace()
                            .color(theme::TEXT_MUTED),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(name)
                                .size(12.0)
                                .strong()
                                .color(if is_active { theme::ACTIVE_GREEN_TEXT } else { Color32::WHITE }),
                        )
                        .truncate(),
                    );
                },
            );
        });
    });
}

fn draw_v_sep(ui: &mut egui::Ui, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, height), egui::Sense::hover());
    ui.painter().line_segment(
        [
            egui::pos2(rect.center().x, rect.min.y + 4.0),
            egui::pos2(rect.center().x, rect.max.y - 4.0),
        ],
        Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
    );
}

fn draw_h_divider(ui: &mut egui::Ui) {
    ui.add_space(10.0);
    let avail = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(avail, 1.0), egui::Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
    );
    ui.add_space(10.0);
}

fn draw_slim_progress_bar(ui: &mut egui::Ui, width: f32, progress: f32, track: Color32, fill: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width.max(20.0), 3.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(1.0), track);
    let fill_w = rect.width() * progress.clamp(0.0, 1.0);
    if fill_w > 0.0 {
        let fill_rect = egui::Rect::from_min_size(rect.min, Vec2::new(fill_w, rect.height()));
        p.rect_filled(fill_rect, Rounding::same(1.0), fill);
    }
}

/// Кнопка переключателя вида (сетка / список) с векторной иконкой единого размера 10x10 px.
fn draw_view_toggle_btn(ui: &mut egui::Ui, is_grid: bool, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(28.0, 28.0), egui::Sense::click());
    let rounding = if is_grid {
        Rounding { nw: 2.0, sw: 2.0, ne: 0.0, se: 0.0 }
    } else {
        Rounding { nw: 0.0, sw: 0.0, ne: 2.0, se: 2.0 }
    };
    let bg = if active {
        ui.visuals().hyperlink_color
    } else if resp.hovered() {
        theme::BG_SURFACE_HOVER
    } else {
        theme::BG_INPUT
    };
    let border = if resp.hovered() && !active {
        theme::BORDER_HOVER
    } else {
        theme::BORDER_STRONG
    };
    let fg = if active { theme::WHITE_BTN_FG } else { theme::TEXT_PRIMARY };

    let p = ui.painter();
    let draw_rect = rect.shrink(0.5);
    p.rect_filled(draw_rect, rounding, bg);
    p.rect_stroke(draw_rect, rounding, Stroke::new(theme::BTN_STROKE_W, border));

    let c = rect.center();
    if is_grid {
        for dx in [-5.0_f32, 1.0_f32] {
            for dy in [-5.0_f32, 1.0_f32] {
                let cell = egui::Rect::from_min_size(
                    egui::pos2(c.x + dx, c.y + dy),
                    Vec2::splat(4.0),
                );
                p.rect_stroke(cell, Rounding::ZERO, Stroke::new(1.1_f32, fg));
            }
        }
    } else {
        let stroke = Stroke::new(1.3_f32, fg);
        for dy in [-3.5_f32, 0.0_f32, 3.5_f32] {
            p.line_segment(
                [egui::pos2(c.x - 5.0, c.y + dy), egui::pos2(c.x + 5.0, c.y + dy)],
                stroke,
            );
        }
    }
    resp
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WindowCaptionIcon {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// Векторная кнопка управления окном с единым размером иконки (9x9 px) и центрированием.
fn draw_window_control_btn(ui: &mut egui::Ui, kind: WindowCaptionIcon) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(40.0, 42.0), egui::Sense::click());
    let hovered = resp.hovered();
    let bg = if hovered {
        if kind == WindowCaptionIcon::Close {
            Color32::from_rgb(196, 43, 28)
        } else {
            Color32::from_rgb(24, 26, 32)
        }
    } else {
        theme::BG_BASE
    };
    let fg = if hovered { Color32::WHITE } else { theme::TEXT_SECONDARY };
    let p = ui.painter();
    if hovered {
        p.rect_filled(rect, Rounding::ZERO, bg);
    }

    let c = rect.center();
    let half = 4.5_f32;
    let stroke = Stroke::new(1.1_f32, fg);
    match kind {
        WindowCaptionIcon::Minimize => {
            p.line_segment(
                [egui::pos2(c.x - half, c.y), egui::pos2(c.x + half, c.y)],
                stroke,
            );
        }
        WindowCaptionIcon::Maximize => {
            p.rect_stroke(
                egui::Rect::from_center_size(c, Vec2::splat(half * 2.0)),
                Rounding::ZERO,
                stroke,
            );
        }
        WindowCaptionIcon::Restore => {
            let back = egui::Rect::from_center_size(
                egui::pos2(c.x + 1.2, c.y - 1.2),
                Vec2::splat(7.0),
            );
            let front = egui::Rect::from_center_size(
                egui::pos2(c.x - 1.2, c.y + 1.2),
                Vec2::splat(7.0),
            );
            p.rect_stroke(back, Rounding::ZERO, stroke);
            p.rect_filled(front, Rounding::ZERO, bg);
            p.rect_stroke(front, Rounding::ZERO, stroke);
        }
        WindowCaptionIcon::Close => {
            p.line_segment(
                [egui::pos2(c.x - half, c.y - half), egui::pos2(c.x + half, c.y + half)],
                stroke,
            );
            p.line_segment(
                [egui::pos2(c.x - half, c.y + half), egui::pos2(c.x + half, c.y - half)],
                stroke,
            );
        }
    }
    resp
}

/// Компактный слайдер с видимой дорожкой, располагающийся вплотную к пресетам.
fn render_compact_slider<Num: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut Num,
    range: std::ops::RangeInclusive<Num>,
    suffix: &str,
    slider_width: f32,
) {
    ui.allocate_ui_with_layout(
        Vec2::new(slider_width + 78.0, 26.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().slider_width = slider_width;
            ui.spacing_mut().interact_size.y = 22.0;
            ui.spacing_mut().button_padding = Vec2::new(8.0, 3.0);
            let visuals = ui.visuals_mut();
            visuals.widgets.inactive.bg_fill = Color32::from_rgb(58, 62, 74);
            visuals.selection.bg_fill = visuals.hyperlink_color;
            let mut slider = egui::Slider::new(value, range)
                .clamping(egui::SliderClamping::Edits)
                .trailing_fill(true);
            if !suffix.is_empty() {
                slider = slider.suffix(suffix);
            }
            ui.add(slider);
        },
    );
}

/// Компактная карточка активной игры фиксированного размера для сетки автофарма.
#[allow(clippy::too_many_arguments)]
fn render_active_batch_card(
    ui: &mut egui::Ui,
    cell_w: f32,
    card_h: f32,
    name: &str,
    is_ipc_live: bool,
    broadcasting_badge: &str,
    running_badge: &str,
    replace_label: &str,
    parallax_theme: crate::parallax::ParallaxTheme,
    icon_tex: Option<&egui::TextureHandle>,
) -> bool {
    let (card_rect, card_resp) = ui.allocate_exact_size(Vec2::new(cell_w, card_h), egui::Sense::hover());
    let hovered = card_resp.hovered();

    let bg = if parallax_theme.is_enabled() {
        if hovered {
            parallax_theme.card_surface_colors(true)
        } else {
            ui.visuals().faint_bg_color
        }
    } else if hovered {
        theme::BG_SURFACE_HOVER
    } else {
        theme::BG_INPUT
    };
    let border = if is_ipc_live {
        theme::ACTIVE_GREEN_BORDER
    } else if hovered {
        theme::BORDER_STRONG
    } else {
        theme::BORDER_SUBTLE
    };

    let draw_rect = card_rect.shrink(0.5);
    let painter = ui.painter();
    painter.rect_filled(draw_rect, Rounding::same(5.0), bg);
    painter.rect_stroke(draw_rect, Rounding::same(5.0), Stroke::new(1.0_f32, border));

    let inner_rect = draw_rect.shrink2(Vec2::new(10.0, 8.0));
    let mut child_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child_ui.set_clip_rect(ui.clip_rect().intersect(inner_rect.expand(1.0)));
    child_ui.spacing_mut().item_spacing = Vec2::new(10.0, 0.0);

    let icon_sz = 32.0_f32;
    if let Some(tex) = icon_tex {
        child_ui.add(
            egui::Image::new(tex)
                .fit_to_exact_size(Vec2::splat(icon_sz))
                .rounding(Rounding::same(4.0)),
        );
    } else {
        theme::draw_monogram_icon(&mut child_ui, icon_sz, name);
    }

    let btn_w = 78.0_f32;
    let btn_h = 26.0_f32;
    let text_w = (inner_rect.width() - icon_sz - btn_w - 20.0).max(50.0);

    child_ui.allocate_ui_with_layout(
        Vec2::new(text_w, inner_rect.height()),
        egui::Layout::top_down(egui::Align::LEFT),
        |ui| {
            ui.add_space(3.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add(
                egui::Label::new(RichText::new(name).size(11.5).strong().color(Color32::WHITE))
                    .truncate(),
            )
            .on_hover_text(name);

            let status_text = if is_ipc_live {
                format!("● {}", broadcasting_badge)
            } else {
                running_badge.to_string()
            };
            ui.add(
                egui::Label::new(
                    RichText::new(status_text)
                        .size(11.0)
                        .color(if is_ipc_live { theme::ACTIVE_GREEN_TEXT } else { theme::TEXT_MUTED }),
                )
                .truncate(),
            );
        },
    );

    let mut replace_clicked = false;
    child_ui.allocate_ui_with_layout(
        Vec2::new(btn_w, inner_rect.height()),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if ui
                .add_sized(Vec2::new(btn_w, btn_h), theme::outline_button(replace_label, theme::TEXT_PRIMARY))
                .clicked()
            {
                replace_clicked = true;
            }
        },
    );

    replace_clicked
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8,
        (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t).round() as u8,
    )
}

fn render_mode_card(
    ui: &mut egui::Ui,
    id: egui::Id,
    selected: bool,
    title: &str,
    desc: &str,
    parallax_theme: crate::parallax::ParallaxTheme,
) -> bool {
    let prev_hovered = ui.ctx().data(|d| d.get_temp::<bool>(id).unwrap_or(false));
    let hover_t = ui.ctx().animate_bool_with_time(id, prev_hovered, 0.16);
    let base_fill = ui.visuals().faint_bg_color;
    let hover_fill = if parallax_theme.is_enabled() {
        parallax_theme.card_surface_colors(true)
    } else {
        Color32::from_rgb(20, 24, 34)
    };
    let fill = lerp_color(base_fill, hover_fill, hover_t);
    let border = if selected {
        lerp_color(theme::ACTIVE_GREEN_BORDER, theme::ACTIVE_GREEN_TEXT, hover_t * 0.6)
    } else {
        lerp_color(theme::BORDER_SUBTLE, theme::BORDER_HOVER, hover_t)
    };

    let card_frame = egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(
            if selected || prev_hovered { 1.25_f32 } else { 1.0_f32 },
            border,
        ))
        .rounding(Rounding::same(5.0))
        .inner_margin(egui::Margin::symmetric(12.0, 8.0));

    let mut radio_clicked = false;
    let resp = card_frame
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                if ui.radio(selected, "").clicked() {
                    radio_clicked = true;
                }
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(title)
                            .size(11.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.label(
                        RichText::new(desc)
                            .size(10.5)
                            .color(theme::TEXT_SECONDARY),
                    );
                });
            });
        })
        .response
        .interact(egui::Sense::click());

    let hovered = resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, hovered));

    resp.clicked() || radio_clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape_uses_texture(shape: &egui::Shape, tex_id: egui::TextureId) -> bool {
        match shape {
            egui::Shape::Mesh(mesh) => mesh.texture_id == tex_id,
            egui::Shape::Rect(rect) => rect.fill_texture_id == tex_id,
            egui::Shape::Vec(shapes) => shapes.iter().any(|s| shape_uses_texture(s, tex_id)),
            _ => false,
        }
    }

    fn has_texture_mesh(shapes: &[egui::epaint::ClippedShape], tex_id: egui::TextureId) -> bool {
        shapes.iter().any(|cs| shape_uses_texture(&cs.shape, tex_id))
    }

    fn click_text_pos(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains(needle) => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
    }

    #[test]
    fn grid_and_list_preserve_cover_texture_and_allow_selecting_uncovered_game() {
        let dir = std::env::temp_dir().join(format!(
            "dgf_grid_list_{}_{}",
            std::process::id(),
            chrono::Local::now().timestamp_micros()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let covered_id = "1442737721201393726";
        let missing_id = "999000111222333444";
        let png = include_bytes!("../assets/petitplanet_icon.png");
        std::fs::write(dir.join(format!("{covered_id}.png")), png).unwrap();

        let mut cache = crate::icon_cache::IconCache::with_dir(Default::default(), dir.clone());
        let ctx = egui::Context::default();
        let start = std::time::Instant::now();
        let tex_id = loop {
            cache.ensure_requested(covered_id);
            cache.poll(&ctx);
            if let Some(tex) = cache.get_texture(covered_id) {
                break tex.id();
            }
            assert!(start.elapsed() < std::time::Duration::from_secs(3), "icon texture did not load");
            std::thread::sleep(std::time::Duration::from_millis(10));
        };

        let t = crate::i18n::get_i18n(Language::En);
        let parallax_theme = crate::parallax::ParallaxTheme::default();
        let mut view_mode = GameViewMode::Grid;

        // Render both games in Grid, click the real List toggle, then click back to Grid.
        for (step, target_mode) in [
            (0usize, GameViewMode::Grid),
            (1, GameViewMode::List),
            (2, GameViewMode::Grid),
        ] {
            if step > 0 {
                let mut grid_rect: Option<egui::Rect> = None;
                let mut list_rect: Option<egui::Rect> = None;
                for phase in 0..3 {
                    let mut events = Vec::new();
                    if phase > 0 {
                        let pos = if target_mode == GameViewMode::List {
                            list_rect.expect("list toggle visible").center()
                        } else {
                            grid_rect.expect("grid toggle visible").center()
                        };
                        events.push(egui::Event::PointerMoved(pos));
                        events.push(egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: phase == 1,
                            modifiers: Default::default(),
                        });
                    }
                    let _ = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                Vec2::new(640.0, 480.0),
                            )),
                            events,
                            ..Default::default()
                        },
                        |ctx| {
                            egui::CentralPanel::default().show(ctx, |ui| {
                                ui.horizontal(|ui| {
                                    let g = draw_view_toggle_btn(ui, true, view_mode == GameViewMode::Grid);
                                    grid_rect = Some(g.rect);
                                    if g.clicked() {
                                        view_mode = GameViewMode::Grid;
                                    }
                                    let l = draw_view_toggle_btn(ui, false, view_mode == GameViewMode::List);
                                    list_rect = Some(l.rect);
                                    if l.clicked() {
                                        view_mode = GameViewMode::List;
                                    }
                                });
                            });
                        },
                    );
                }
            }
            assert_eq!(view_mode, target_mode);
            for (game_id, game_name, expect_tex) in [
                (covered_id, "0 Degrees", true),
                (missing_id, "No Cover Sample", false),
            ] {
                let mut launch_btn_pos = None;
                let mut launched = None;
                for phase in 0..3 {
                    let mut events = Vec::new();
                    if phase > 0 {
                        let pos = launch_btn_pos.expect("launch button visible");
                        events.push(egui::Event::PointerMoved(pos));
                        events.push(egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: phase == 1,
                            modifiers: Default::default(),
                        });
                    }
                    let out = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                Vec2::new(640.0, 480.0),
                            )),
                            events,
                            ..Default::default()
                        },
                        |ctx| {
                            egui::CentralPanel::default().show(ctx, |ui| {
                                let mut fav = None;
                                let mut stop = false;
                                let mut borders = Vec::new();
                                let icon_tex = cache.get_texture(game_id);
                                if view_mode == GameViewMode::Grid {
                                    render_game_grid_card(
                                        ui,
                                        &t,
                                        260.0,
                                        196.0,
                                        game_name,
                                        "sample.exe",
                                        game_id,
                                        false,
                                        false,
                                        15,
                                        parallax_theme,
                                        icon_tex,
                                        None,
                                        &mut launched,
                                        &mut fav,
                                        &mut stop,
                                        &mut borders,
                                    );
                                } else {
                                    render_game_list_row(
                                        ui,
                                        &t,
                                        560.0,
                                        44.0,
                                        0,
                                        game_name,
                                        "sample.exe",
                                        game_id,
                                        false,
                                        false,
                                        15,
                                        parallax_theme,
                                        icon_tex,
                                        &mut launched,
                                        &mut fav,
                                        &mut stop,
                                    );
                                }
                            });
                        },
                    );
                    if phase == 0 {
                        assert_eq!(has_texture_mesh(&out.shapes, tex_id), expect_tex);
                        launch_btn_pos = click_text_pos(&out.shapes, "15");
                    }
                }
                assert_eq!(
                    launched.as_ref().map(|(n, _, id)| (n.as_str(), id.as_str())),
                    Some((game_name, game_id))
                );
            }
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
