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
