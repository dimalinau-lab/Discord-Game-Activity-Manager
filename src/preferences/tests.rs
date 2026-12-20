use super::*;
use transfer::Profile;

fn app() -> GameFarmerApp {
    let mut a = GameFarmerApp::from_settings(
        AppSettings {
            onboarding_completed: true,
            ..Default::default()
        },
        AutoUpdater::new(),
    );
    a.app_mode = AppMode::Settings;
    a
}

#[test]
fn pages_and_search_work_at_both_widths() {
    let mut a = app();
    let ctx = egui::Context::default();
    for lang in [Language::Ru, Language::En, Language::Uk] {
        a.language = lang;
        for width in [420., 940.] {
            for page in [
                Page::General,
                Page::Appearance,
                Page::Performance,
                Page::Privacy,
                Page::Alerts,
                Page::Data,
                Page::Diagnostics,
                Page::Updates,
            ] {
                a.settings_view.page = page;
                let out = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 550.),
                        )),
                        ..Default::default()
                    },
                    |ctx| a.update_ui(ctx),
                );
                assert!(!out.shapes.is_empty());
                assert_eq!(a.settings_view.page, page);
            }
        }
    }
    for (q, page) in [
        ("FPS", Page::Performance),
        ("токен", Page::Privacy),
        ("гучність", Page::Alerts),
        ("автозапуск", Page::General),
    ] {
        a.settings_view.search = q.into();
        let modifiers = egui::Modifiers::COMMAND;
        let input = egui::RawInput {
            modifiers,
            events: vec![egui::Event::Key {
                key: egui::Key::F,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| a.update_ui(ctx));
        assert!(ctx.memory(|mem| mem.focused().is_some()));
        assert_eq!(a.settings_view.page, page);
        assert!(!a.settings_view.focus_search);
    }
}

#[test]
fn private_values_are_masked_and_absent_from_reports() {
    let mut a = app();
    a.settings_view.page = Page::Privacy;
    a.token_input = "synthetic-input".into();
    a.discord_token = Some("synthetic-session".into());
    a.stored_encrypted_token = Some("synthetic-stored".into());
    a.add_log("synthetic-log");
    assert!(!a
        .redact("synthetic-input synthetic-session synthetic-stored")
        .contains("synthetic"));
    assert!(!format!("{:?}", a.diagnostic_rows()).contains("synthetic"));
    let now = Instant::now();
    for case in 0..5 {
        a.token_revealed = true;
        a.settings_view.reveal_until = Some(now + Duration::from_secs(10));
        a.settings_view.page = if case == 1 {
            Page::Alerts
        } else {
            Page::Privacy
        };
        a.is_hidden_to_tray = case == 2;
        a.options.streamer = case == 3;
        a.protect_input(case != 0, now);
        assert_eq!(a.token_revealed, case == 4);
        a.protect_input(true, now + Duration::from_secs(10));
        assert!(!a.token_revealed);
    }
    a.change_storage(false);
    assert!(a.stored_encrypted_token.is_none() && a.discord_token.is_some());
    a.set_operating_mode(OperatingMode::PhoenixNoQuests, &egui::Context::default());
    assert!(a.token_input.is_empty() && a.discord_token.is_none());
}

#[test]
fn profile_is_strict_and_does_not_transfer_identity_or_startup() {
    let mut a = app();
    a.token_input = "synthetic-input".into();
    a.discord_token = Some("synthetic-session".into());
    a.stored_encrypted_token = Some("synthetic-stored".into());
    a.options.fps = 30;
    let path = std::env::temp_dir().join(format!("profile-027-{}.json", std::process::id()));
    let profile = Profile::capture(&a);
    profile.write(&path).unwrap();
    assert!(profile.write(&path).is_err());
    let data = std::fs::read_to_string(&path).unwrap();
    for forbidden in [
        "synthetic",
        "token",
        "start_games",
        "start_hidden",
        "streamer",
    ] {
        assert!(!data.contains(forbidden));
    }
    let mut b = app();
    b.options.start_games = true;
    b.options.streamer = true;
    Profile::read(&path).unwrap().apply(&mut b);
    assert_eq!(Profile::capture(&b), profile);
    assert!(b.options.start_games && b.options.streamer && b.discord_token.is_none());
    for (key, value) in [
        ("discord_token", 1),
        ("version", 2),
        ("fps", 99),
        ("volume", 101),
        ("opacity", 44),
        ("accent", 4),
        ("until", 24),
    ] {
        let mut v: serde_json::Value = serde_json::from_str(&data).unwrap();
        v[key] = value.into();
        std::fs::write(&path, v.to_string()).unwrap();
        assert!(Profile::read(&path).is_err());
    }
    std::fs::write(&path, format!("{data}{}", " ".repeat(16385))).unwrap();
    assert!(Profile::read(&path).is_err());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn startup_and_frame_preferences_roundtrip() {
    let mut o: Options = serde_json::from_str("{}").unwrap();
    assert!(o.start_hidden && !o.start_games);
    for hidden in [true, false] {
        for games in [true, false] {
            o.start_hidden = hidden;
            o.start_games = games;
            for sign_in in [false, true] {
                for tray in [false, true] {
                    let action = o.startup(sign_in, tray);
                    assert_eq!(action.hide, hidden && tray && sign_in);
                    assert_eq!(action.rotate, games && sign_in);
                }
            }
            assert_eq!(
                serde_json::from_str::<Options>(&serde_json::to_string(&o).unwrap()).unwrap(),
                o
            );
        }
    }
    for fps in [15, 30, 60, 120] {
        o.fps = fps;
        assert_eq!(
            o.frame_delay(true),
            Duration::from_secs_f64(1. / f64::from(fps))
        );
    }
    o.economy = true;
    assert_eq!(o.frame_delay(true), Duration::from_millis(200));
    o.fps = 0;
    assert_eq!(o.validated().fps, 60);
}

#[test]
fn quiet_hours_and_independent_alert_switches() {
    let mut o = Options {
        quiet: true,
        ..Default::default()
    };
    for h in 0..24 {
        assert_eq!(o.permits(Alert::Timer, h), (8..22).contains(&h));
    }
    o.from = 9;
    o.until = 12;
    assert!(!o.permits(Alert::Queue, 9));
    assert!(o.permits(Alert::Queue, 12));
    o.until = 9;
    assert!(!o.permits(Alert::Update, 15));
    o.quiet = false;
    let events = [Alert::Timer, Alert::Queue, Alert::Connection, Alert::Update];
    for muted in events {
        o.alerts = [true; 4];
        o.alerts[muted as usize] = false;
        for e in events {
            assert_eq!(o.permits(e, 10), e != muted);
        }
    }
}

#[test]
fn session_only_save_retries_without_writing_credentials() {
    let mut a = app();
    assert!(!a.remember_token);
    a.token_input = "synthetic-input".into();
    a.discord_token = Some("synthetic-session".into());
    a.stored_encrypted_token = Some("synthetic-stored".into());
    a.options.fps = 15;
    let dir = std::env::temp_dir().join(format!("save-027-{}", std::process::id()));
    let path = dir.join("test.json");
    a.persist_settings_to(&path);
    assert!(a.save_retry.is_some());
    a.settings_view.load_failed = true;
    std::fs::create_dir(&dir).unwrap();
    a.persist_settings_to(&path);
    assert!(a.save_retry.is_none() && !a.settings_view.load_failed);
    let loaded = AppSettings::load_from(&path).unwrap();
    assert_eq!(loaded.options.fps, 15);
    assert_eq!(loaded.remember_token, Some(false));
    assert!(loaded.discord_token.is_none());
    assert!(!std::fs::read_to_string(&path)
        .unwrap()
        .contains("synthetic"));
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn local_slots_and_backup_exclude_credentials_and_restore_appearance() {
    let mut a = app();
    let dir = std::env::temp_dir().join(format!("library-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    a.settings_view.profiles = transfer::Library::load(dir.clone());
    a.token_input = "synthetic-private".into();
    a.discord_token = Some("synthetic-private".into());
    a.remember_token = true;
    a.options.accent = 2;
    a.options.opacity = 65;
    a.backup_profile();
    for slot in 0..3 {
        let p = Profile::capture(&a);
        a.settings_view.profiles.store(slot, p).unwrap();
    }
    a.options.accent = 1;
    a.options.opacity = 93;
    a.backup_profile();
    let old = Profile::read(&dir.join("preferences-previous.json")).unwrap();
    assert_eq!(
        Profile::read(&dir.join("preferences-backup.json")).unwrap(),
        Profile::capture(&a)
    );
    old.apply(&mut a);
    assert_eq!(a.options.accent, 2);
    assert_eq!(a.options.opacity, 65);
    assert!(a.remember_token && a.discord_token.is_some());
    let mut n = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let file = entry.unwrap().path();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(!text.contains("synthetic") && !text.contains("token"));
        Profile::read(&file).unwrap();
        std::fs::remove_file(file).unwrap();
        n += 1;
    }
    assert_eq!(n, 5);
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn old_profile_files_get_safe_appearance_defaults() {
    let source = app();
    let mut value = serde_json::to_value(Profile::capture(&source)).unwrap();
    value.as_object_mut().unwrap().remove("accent");
    value.as_object_mut().unwrap().remove("opacity");
    let legacy: Profile = serde_json::from_value(value).unwrap();
    assert_eq!(legacy, Profile::capture(&source));
}

#[test]
fn nested_panel_opacity_tracks_slider_without_fading_accent() {
    let mut o = Options::default();
    let accent = o.accent_color();
    let mut previous = 0;
    for opacity in 45..=100 {
        o.opacity = opacity;
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                o.style_content(ui);
                let v = ui.visuals();
                let alpha = v.faint_bg_color.a();
                assert_eq!(alpha, v.extreme_bg_color.a());
                assert_eq!(alpha, v.widgets.inactive.weak_bg_fill.a());
                assert!(alpha >= previous && alpha <= v.panel_fill.a());
                assert_eq!(alpha == 255, opacity == 100);
                assert_eq!(
                    theme::catalog_fill(ui, theme::BG_INPUT).a(),
                    o.panel_color().a()
                );
                assert_eq!(o.accent_color(), accent);
                previous = alpha;
            });
        });
    }
}

#[test]
fn profile_conflicts_preserve_files() {
    let mut a = app();
    let dir = std::env::temp_dir().join(format!("conflict-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("profile-1.json");
    let backup = dir.join("preferences-backup.json");
    for file in [&path, &backup] {
        std::fs::write(file, b"{").unwrap();
    }
    let mut lib = transfer::Library::load(dir.clone());
    for (slot, file) in [(0, &path), (3, &backup)] {
        assert!(lib.store(slot, Profile::capture(&a)).is_err());
        assert_eq!(std::fs::read(file).unwrap(), b"{");
    }
    std::fs::remove_file(&path).unwrap();
    let mut lib = transfer::Library::load(dir.clone());
    lib.store(0, Profile::capture(&a)).unwrap();
    a.options.economy = !a.options.economy;
    let changed = serde_json::to_vec(&Profile::capture(&a)).unwrap();
    std::fs::write(&path, &changed).unwrap();
    assert!(lib.store(0, Profile::capture(&a)).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), changed);
    let mut lib = transfer::Library::load(dir.clone());
    lib.store(0, Profile::capture(&app())).unwrap();
    for file in [path, backup] {
        std::fs::remove_file(file).unwrap();
    }
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn appearance_reset_preserves_catalog_and_performance() {
    let mut a = app();
    a.options.opacity = 45;
    a.options.economy = true;
    a.options.sort_mode = GameSortMode::NameDesc;
    a.options.view_mode = GameViewMode::List;
    let reset = Profile::appearance_defaults(&a);
    assert!(!reset.differences(&a).is_empty());
    reset.clone().apply(&mut a);
    assert!(reset.differences(&a).is_empty());
    assert_eq!(a.options.opacity, Options::default().opacity);
    assert!(a.options.economy);
    let loaded: Options = serde_json::from_slice(&serde_json::to_vec(&a.options).unwrap()).unwrap();
    assert_eq!(loaded.sort_mode, GameSortMode::NameDesc);
    assert_eq!(loaded.view_mode, GameViewMode::List);
    assert_eq!(
        serde_json::from_str::<Options>("{}").unwrap(),
        Options::default()
    );
}
