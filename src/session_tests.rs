use super::*;
use quest_api::QuestsSyncEvent as Event;

fn offline_app() -> GameFarmerApp {
    let settings = AppSettings {
        onboarding_completed: true,
        parallax_enabled: false,
        parallax_theme: Some(parallax::ParallaxTheme::Off),
        ..Default::default()
    };
    let mut app = GameFarmerApp::from_settings(settings, AutoUpdater::new());
    app.all_games.clear();
    app.custom_games.clear();
    app
}

fn frame(app: &mut GameFarmerApp) {
    let ctx = egui::Context::default();
    let output = ctx.run(Default::default(), |ctx| app.update_ui(ctx));
    assert!(!output.shapes.is_empty());
}

#[test]
fn elapsed_time_preserves_fractions_and_excludes_idle_gaps() {
    let mut run = Session::default();
    let t = Instant::now();
    run.start(RunKind::Random, t);
    assert_eq!(run.total(t + Duration::from_secs(47)).as_secs(), 47);
    run.stop(t + Duration::from_millis(47750));
    run.start(RunKind::Queue, t + Duration::from_secs(100));
    let end = t + Duration::from_millis(100250);
    assert_eq!(run.total(end), Duration::from_secs(48));
    run.stop(end);
    assert_eq!(
        run.total(end + Duration::from_secs(90)),
        Duration::from_secs(48)
    );
}

#[test]
fn settings_dont_change_rotation_or_force_tab_switch() {
    let mut app = offline_app();
    app.app_mode = AppMode::Settings;
    app.session
        .start(RunKind::Random, Instant::now() - Duration::from_secs(901));
    frame(&mut app);
    assert_eq!(app.app_mode, AppMode::Settings);
    assert!(app
        .logs
        .iter()
        .any(|s| s.contains(get_i18n(app.language).log_batch_rotated)));
    // Empty catalog: rotation attempted, no process and no phantom session.
    assert_eq!(app.session.kind(), None);
}

#[test]
fn random_tab_cannot_shorten_or_rotate_a_single_session() {
    let mut app = offline_app();
    app.app_mode = AppMode::RandomBatch;
    app.interval_minutes = 60;
    app.session
        .start(RunKind::Single, Instant::now() - Duration::from_secs(1500));
    frame(&mut app);
    frame(&mut app);
    assert_eq!(app.interval_minutes, 60);
    assert_eq!(app.session.kind(), Some(RunKind::Single));
}

#[test]
fn timer_does_not_announce_rewards() {
    let mut app = offline_app();
    for lang in [Language::Ru, Language::Uk, Language::En] {
        app.language = lang;
        app.session.start(RunKind::Single, Instant::now());
        app.handle_timer_finished(RunKind::Single);
        assert_eq!(app.session.kind(), None);
        assert!(!app.timer_attention_pending);
        assert!(app.quest_rewards_banner.is_none());
        assert!(app
            .logs
            .last()
            .unwrap()
            .ends_with(get_i18n(lang).log_timer_elapsed));
    }
}

#[test]
fn restart_rejects_queued_and_late_messages_but_preserves_sync() {
    let mut app = offline_app();
    app.session.start(RunKind::Queue, Instant::now());
    let old = app.worker.events.clone();
    let logs = app.worker.logs.clone();
    let finished = || Event::AllQuestsFinished {
        completed_quests: vec!["old".into()],
        skipped_quests: vec![],
        stopped_early: false,
    };
    old.send(finished()).unwrap();
    logs.send("stale".into()).unwrap();
    app.quests_loading = true;
    app.quests_event_tx
        .send(Event::Loaded {
            token: None,
            quests: Ok(vec![]),
        })
        .unwrap();
    app.stop_farming();
    app.session
        .start(RunKind::Queue, Instant::now() - Duration::from_secs(3600));
    assert!(old.send(finished()).is_err());
    assert!(logs.send("late".into()).is_err());
    app.worker
        .events
        .send(Event::ActiveQuestChanged {
            quest_id: Some("new".into()),
            active_label: None,
        })
        .unwrap();
    frame(&mut app);
    assert!(!app.quests_loading);
    assert_eq!(app.active_quest_id.as_deref(), Some("new"));
    assert_eq!(app.session.kind(), Some(RunKind::Queue));
    assert!(app.active_quest_status.is_none());
    assert!(app.quest_rewards_banner.is_none());
    app.worker
        .events
        .send(Event::AllQuestsFinished {
            completed_quests: vec!["new".into()],
            skipped_quests: vec![],
            stopped_early: false,
        })
        .unwrap();
    frame(&mut app);
    assert_eq!(app.session.kind(), None);
    assert_eq!(
        app.quest_rewards_banner.as_ref().unwrap().completed_quests,
        ["new"]
    );
}

#[test]
fn terminal_video_error_clears_ui_and_timer() {
    let mut app = offline_app();
    app.session.start(RunKind::Single, Instant::now());
    app.active_quest_id = Some("video".into());
    app.worker.logs.send("90%".into()).unwrap();
    app.worker
        .events
        .send(Event::VideoFinished(Err("offline".into())))
        .unwrap();
    frame(&mut app);
    assert_eq!(app.session.kind(), None);
    assert!(app.active_quest_id.is_none());
    assert!(app.active_quest_status.is_none());
    assert!(app.quest_rewards_banner.is_none());
    assert!(app.logs.iter().any(|line| line.contains("offline")));
}

#[test]
fn child_waits_on_pipe() {
    if std::env::var_os("DGF_TEST_CHILD").is_some() {
        let mut buf = String::new();
        std::io::stdin().read_line(&mut buf).unwrap();
    }
}

#[test]
fn failed_replacement_preserves_real_process_and_success_swaps_it() {
    fn command() -> Command {
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.args(["--exact", "session_tests::child_waits_on_pipe"])
            .env("DGF_TEST_CHILD", "1")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null());
        cmd
    }
    let game = |name: &str| ActiveGame {
        name: name.into(),
        app_id: String::new(),
        exe_name: String::new(),
    };
    let mut app = offline_app();
    app.running_processes.push(RunningProcess {
        child: command().spawn().unwrap(),
        game: game("old"),
    });
    let pid = app.running_processes[0].child.id();
    app.replace_batch_game(0); // No candidates.
    let slot = &mut app.running_processes[0];
    let mut missing = Command::new(std::env::current_exe().unwrap().with_extension("missing"));
    assert!(slot
        .replace_with(&mut missing, game("bad"), &app.job_object)
        .is_err());
    assert_eq!(slot.child.id(), pid);
    assert_eq!(slot.game.name, "old");
    assert!(slot.child.try_wait().unwrap().is_none());
    slot.replace_with(&mut command(), game("new"), &app.job_object)
        .unwrap();
    assert_ne!(slot.child.id(), pid);
    assert_eq!(slot.game.name, "new");
    assert!(slot.child.try_wait().unwrap().is_none());
    slot.child.kill().unwrap();
    slot.child.wait().unwrap();
}

#[test]
fn safe_mode_cancels_worker_and_drops_pending_catalog_and_enrollment() {
    let mut app = offline_app();
    app.operating_mode = OperatingMode::ClassicElectron;
    app.session.start(RunKind::Queue, Instant::now());
    let signal = Arc::new(AtomicBool::new(false));
    app.quest_stop_signal = Some(signal.clone());
    let old = app.quests_event_tx.clone();
    let account = app.account_cancel.clone();
    let worker = app.worker.events.clone();
    app.quests_loading = true;
    app.quests_enrolling_id = Some("old".into());
    let late = || Event::Loaded {
        token: None,
        quests: Err("stale".into()),
    };
    old.send(late()).unwrap();
    app.set_operating_mode(OperatingMode::PhoenixNoQuests, &egui::Context::default());
    assert!(signal.load(Ordering::Acquire));
    assert!(account.load(Ordering::Acquire));
    assert!(old.send(late()).is_err());
    assert!(worker.send(late()).is_err());
    frame(&mut app);
    assert_eq!(app.session.kind(), None);
    assert!(app.quests_error.is_none() && !app.quests_loading);
    assert!(app.quests_enrolling_id.is_none());
}

#[test]
fn safe_mode_preserves_local_rotation() {
    let mut app = offline_app();
    app.operating_mode = OperatingMode::ClassicElectron;
    app.session.start(RunKind::Random, Instant::now());
    app.set_operating_mode(OperatingMode::PhoenixNoQuests, &egui::Context::default());
    assert_eq!(app.session.kind(), Some(RunKind::Random));
}

#[test]
fn damaged_settings_survive_load_and_are_backed_up_before_atomic_save() {
    let dir = std::env::temp_dir().join(format!(
        "settings-recovery-{}-{}",
        std::process::id(),
        Local::now().timestamp_micros()
    ));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("settings.json");
    std::fs::write(&path, b"{broken").unwrap();
    assert!(AppSettings::load_from(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"{broken");
    let mut settings = AppSettings::default();
    settings.save_to(&path).unwrap();
    settings.interval_minutes = 42;
    settings.save_to(&path).unwrap();
    assert_eq!(AppSettings::load_from(&path).unwrap(), settings);
    let backup = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p != &path)
        .unwrap();
    assert_eq!(std::fs::read(&backup).unwrap(), b"{broken");
    std::fs::remove_file(backup).unwrap();
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn exited_process_is_removed_and_last_exit_stops_session() {
    let mut app = offline_app();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .arg("--list")
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    child.wait().unwrap();
    app.running_processes.push(RunningProcess {
        child,
        game: ActiveGame {
            name: "exited".into(),
            app_id: String::new(),
            exe_name: String::new(),
        },
    });
    app.session.start(RunKind::Single, Instant::now());
    frame(&mut app);
    assert!(app.running_processes.is_empty());
    assert_eq!(app.session.kind(), None);
    assert!(!app.timer_attention_pending);
}

#[cfg(windows)]
#[test]
fn windows_tray_stop_and_expiry_work_without_paint() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, IsWindowVisible,
    };
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            0,
            0,
            0,
            120,
            120,
            0,
            0,
            0,
            std::ptr::null(),
        )
    };
    assert_ne!(hwnd, 0);
    let ctx = egui::Context::default();
    let mut app = offline_app();
    app.init_tray(ctx.clone(), hwnd);
    let tx = app
        .tray_manager
        .as_ref()
        .expect("native tray")
        .test_tx
        .clone();
    app.hide_to_tray(&ctx);
    app.session
        .start(RunKind::Single, Instant::now() - Duration::from_secs(901));
    let runtime = DesktopApp::new(app, ctx).unwrap();
    let wait_until = |check: fn(&GameFarmerApp) -> bool| {
        let start = Instant::now();
        while !check(&runtime.state.lock().unwrap()) {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(25));
        }
    };
    wait_until(|a| a.session.kind().is_none());
    {
        let mut app = runtime.state.lock().unwrap();
        assert!(app
            .logs
            .iter()
            .any(|s| s.ends_with(get_i18n(app.language).log_timer_elapsed)));
        app.session.start(RunKind::Queue, Instant::now());
    }
    tx.send(tray::TrayAction::StopGames).unwrap();
    tx.send(tray::TrayAction::Hide).unwrap();
    wait_until(|a| a.session.kind().is_none());
    assert_eq!(unsafe { IsWindowVisible(hwnd) }, 0);
    tx.send(tray::TrayAction::Show).unwrap();
    wait_until(|a| !a.is_hidden_to_tray);
    runtime.state.lock().unwrap().hide_to_tray(&egui::Context::default());
    tx.send(tray::TrayAction::Sound).unwrap();
    tx.send(tray::TrayAction::Statistics).unwrap();
    wait_until(|a| !a.is_hidden_to_tray && a.options.sound && a.app_mode == AppMode::Statistics);
    tx.send(tray::TrayAction::Settings).unwrap();
    {
        let mut app = runtime.state.lock().unwrap();
        frame(&mut app);
        assert_eq!(app.app_mode, AppMode::Settings);
        assert_eq!(app.prev_mode, AppMode::Statistics);
    }
    drop(runtime);
    unsafe {
        DestroyWindow(hwnd);
    }
}

#[test]
fn safe_mode_stops_optional_account_worker_without_killing_local_session() {
    let mut app = offline_app();
    app.operating_mode = OperatingMode::ClassicElectron;
    app.session.start(RunKind::Single, Instant::now());
    let stop = Arc::new(AtomicBool::new(false));
    app.quest_stop_signal = Some(stop.clone());
    app.set_operating_mode(OperatingMode::PhoenixNoQuests, &egui::Context::default());
    assert!(stop.load(Ordering::Acquire));
    assert_eq!(app.session.kind(), Some(RunKind::Single));
    assert!(app.discord_token.is_none());
}

#[test]
fn rotation_controls_fit_and_preserve_values() {
    let mut app = offline_app();
    let ctx = egui::Context::default();
    app.batch_size = 11;
    for lang in [Language::Ru, Language::Uk, Language::En] {
        app.language = lang;
        for width in [300., 530., 612.] {
            for minutes in [5, 16, 60] {
                app.interval_minutes = minutes;
                let output = ctx.run(egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width + 16., 800.))),
                    ..Default::default()
                }, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.set_width(width);
                        app.rotation_controls(ui, &get_i18n(lang));
                        assert!(ui.min_rect().width() <= width + 1., "{width} -> {}", ui.min_rect().width());
                    });
                });
                let preset_rows: Vec<_> = output.shapes.iter().filter_map(|shape| {
                    if let egui::Shape::Text(t) = &shape.shape {
                        if ["4", "6", "8", "12", "16"].contains(&t.galley.text()) {
                            return Some(t.pos.y);
                        }
                    }
                    None
                }).collect();
                assert!(preset_rows.len() >= 5);
                let last = &preset_rows[preset_rows.len()-5..];
                assert!(last.iter().all(|y| (y-last[0]).abs() < 2.0));
                assert_eq!(app.interval_minutes, minutes);
                assert_eq!(app.batch_size, 11);
                assert!(app.session.kind().is_none());
            }
        }
    }
}
