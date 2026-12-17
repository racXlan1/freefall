use super::*;
use eframe::App;

fn render(ctx: &Context, a: &mut Desk, events: Vec<Event>) {
    let input = RawInput {
        screen_rect: Some(rect(0., 0., 1024., 700.)),
        events,
        ..Default::default()
    };
    let _ = ctx.run_ui(input, |ui| a.ui(ui, &mut eframe::Frame::_new_kittest()));
}
fn click_at(ctx: &Context, a: &mut Desk, x: f32, y: f32) {
    let pos = pos2(x, y);
    render(ctx, a, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        render(
            ctx,
            a,
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }],
        );
    }
    render(ctx, a, vec![]);
}
fn create() -> (Context, Desk) {
    let ctx = Context::default();
    let mut a = Desk::new(&ctx);
    a.model = Model::new(0);
    a.draft = a.model.clone();
    a.sync(
        &ctx,
        vec![WindowEntry {
            app: "msedge".into(),
            hwnd: 10,
            pid: 101,
            title: "示例".into(),
            minimized: false,
            count: 2,
            icon: None,
        }],
    );
    render(&ctx, &mut a, vec![]);
    (ctx, a)
}

#[test]
fn pick_edge_type_task_and_require_confirmation() {
    let (ctx, mut a) = create();
    click_at(&ctx, &mut a, 93., 201.);
    assert_eq!(a.active, Some(10));
    click_at(&ctx, &mut a, 897., 98.);
    assert!(a.operate);
    click_at(&ctx, &mut a, 420., 194.);
    render(&ctx, &mut a, vec![Event::Text("测试中文输入".into())]);
    assert_eq!(a.task, "测试中文输入");
    click_at(&ctx, &mut a, 925., 375.);
    assert!(a.dialog == Dialog::Confirm && a.run.is_none());
    click_at(&ctx, &mut a, 80., 86.);
    assert!(a.dialog == Dialog::None && a.run.is_none());
}

#[test]
fn background_turns_edit_persist_and_lock_while_running() {
    let file = std::env::temp_dir().join(format!(
        "desk-limits-test-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let (ctx, mut a) = create();
    a.load_turn_limit(file.clone());
    assert_eq!(a.turn_limit, 30);
    click_at(&ctx, &mut a, 866., 312.);
    assert_eq!(a.turn_limit, 30, "hidden in analysis mode");
    click_at(&ctx, &mut a, 898., 99.);
    click_at(&ctx, &mut a, 866., 312.);
    assert_eq!(a.turn_limit, 31);
    click_at(&ctx, &mut a, 798., 312.);
    assert_eq!(a.turn_limit, 30);
    click_at(&ctx, &mut a, 832., 312.);
    render(&ctx, &mut a, vec![Event::Text("42".into())]);
    assert_eq!(a.turn_limit, 42);
    click_at(&ctx, &mut a, 866., 312.);
    assert_eq!(a.turn_limit, 43);
    assert!(!a.limit_unsaved);
    let (_, mut restarted) = create();
    restarted.load_turn_limit(file.clone());
    assert_eq!(restarted.turn_limit, 43);
    assert!(!restarted.auto_approve && !restarted.start_prompt.skip);
    start_simulated(&ctx, &mut a);
    click_at(&ctx, &mut a, 798., 312.);
    assert_eq!(a.turn_limit, 43);
    wait_for_decision_or_end(&ctx, &mut a);
    assert!(a.pending.is_some(), "{}", a.report.msg);
    a.answer_approval(false);
    wait_for_decision_or_end(&ctx, &mut a);
    for bad in ["0", "1000", "3.5", "-4", "true", "\"7\"", "4294967297", "?"] {
        fs::write(&file, format!(r#"{{"max_turns":{bad}}}"#)).unwrap();
        restarted.load_turn_limit(file.clone());
        assert_eq!(restarted.turn_limit, 30);
    }
    fs::remove_file(file).unwrap();
}

#[test]
fn change_provider_forgets_unsubmitted_keys() {
    let (ctx, mut a) = create();
    click_at(&ctx, &mut a, 411., 31.);
    assert!(a.settings);
    click_at(&ctx, &mut a, 134., 237.);
    assert_eq!(a.draft.vendor, 1);
    click_at(&ctx, &mut a, 398., 225.);
    render(&ctx, &mut a, vec![Event::Paste("mock_secret_only".into())]);
    assert!(!a.key.is_empty());
    click_at(&ctx, &mut a, 891., 102.);
    assert_eq!(a.draft.region, 1);
    assert!(a.key.is_empty());
    click_at(&ctx, &mut a, 109., 307.);
    assert_eq!(a.draft.vendor, 2);
    a.handle(&ctx,Act::Models,json!({"ok":true,"source":"saved","models":["gpt-5.4-mini","example"],"vision":{"example":false}}),0.1);
    assert!(a.dialog == Dialog::Models);
    assert_eq!(a.choices[0], "gpt-5.4-mini");
    assert_eq!(a.vision_for("example"), Some(false));
}

#[test]
fn openrouter_public_catalog_and_key_are_separate_from_direct_providers() {
    let (ctx, mut a) = create();
    click_at(&ctx, &mut a, 411., 31.);
    click_at(&ctx, &mut a, 134., 388.);
    assert_eq!(a.draft.provider(), "openrouter");
    assert_eq!(a.source, "missing");
    assert_eq!(a.draft.id, "openai/gpt-4o-mini");
    let alias = "~vendor/model-latest:free";
    a.handle(
        &ctx,
        Act::Models,
        json!({
            "ok":true, "source":"missing",
            "models":["test/text-only","test/new",alias],
            "vision":{"test/text-only":false,alias:true}
        }),
        0.1,
    );
    assert_eq!(a.choices, [alias, "test/new", "test/text-only"]);
    for _ in 0..3 {
        render(&ctx, &mut a, vec![]);
    }
    click_at(&ctx, &mut a, 475., 330.);
    assert_eq!(a.draft.id, alias);
    assert!(a.draft.valid() && a.dialog == Dialog::None);
    assert_eq!(a.vision_for(alias), Some(true));
    assert_eq!(a.vision_for("test/text-only"), Some(false));
    assert_eq!(a.vision_for("test/new"), None);
    let loaded = Model::from_value(&a.draft.value());
    assert_eq!(loaded.provider(), "openrouter");
    assert_eq!(loaded.id, alias);
    click_at(&ctx, &mut a, 405., 224.);
    render(
        &ctx,
        &mut a,
        vec![Event::Paste("openrouter-mock-only".into())],
    );
    assert!(!a.key.is_empty());
    assert_eq!(a.vision_for(alias), Some(true));
    click_at(&ctx, &mut a, 132., 308.);
    assert_eq!(a.draft.provider(), "openai");
    assert!(a.key.is_empty() && a.choices.is_empty());
    a.draft.id = alias.into();
    assert!(!a.draft.valid());
}

fn start_simulated(ctx: &Context, a: &mut Desk) {
    a.windows[0].app = "FixtureApp".into();
    a.active = Some(10);
    a.operate = true;
    a.task = "模拟发送".into();
    a.report = Report::default();
    a.run = Some((
        Act::Operate,
        Run::fixture(ctx, a.auto_approve, a.turn_limit).unwrap(),
    ));
}

fn wait_for_decision_or_end(ctx: &Context, a: &mut Desk) {
    let deadline = Instant::now() + Duration::from_secs(16);
    while a.pending.is_none() && a.run.is_some() {
        assert!(Instant::now() < deadline, "{}", a.report.msg);
        std::thread::sleep(Duration::from_millis(25));
        a.tick(ctx);
    }
    for _ in 0..3 {
        render(ctx, a, vec![]);
    }
}

#[test]
fn step_dialog_clicks_reach_the_simulated_client() {
    let (ctx, mut a) = create();
    assert!(!a.auto_approve);
    start_simulated(&ctx, &mut a);
    for expected in ["sample", "return"] {
        wait_for_decision_or_end(&ctx, &mut a);
        let request = a.pending.as_ref().expect(&a.report.msg);
        assert!(request.summary.contains(expected));
        click_at(&ctx, &mut a, 684., 450.);
        assert!(a.pending.is_none());
    }
    wait_for_decision_or_end(&ctx, &mut a);
    assert!(a.run.is_none());
    assert_eq!(a.report.msg, "finished");
    start_simulated(&ctx, &mut a);
    wait_for_decision_or_end(&ctx, &mut a);
    assert!(a.pending.is_some());
    click_at(&ctx, &mut a, 557., 450.);
    wait_for_decision_or_end(&ctx, &mut a);
    assert!(
        a.run.is_none() && a.report.msg.contains("已拒绝"),
        "{}",
        a.report.msg
    );
}

#[test]
fn check_all_is_opt_in_and_does_not_persist_on_restart() {
    let (ctx, mut a) = create();
    click_at(&ctx, &mut a, 898., 99.);
    click_at(&ctx, &mut a, 768., 375.);
    assert!(a.auto_approve);
    start_simulated(&ctx, &mut a);
    render(&ctx, &mut a, vec![]);
    click_at(&ctx, &mut a, 768., 375.);
    assert!(a.auto_approve);
    wait_for_decision_or_end(&ctx, &mut a);
    assert!(a.pending.is_none() && a.run.is_none());
    assert_eq!(a.report.msg, "finished");
    assert!(a.auto_approve);
    assert!(!create().1.auto_approve);
    click_at(&ctx, &mut a, 768., 375.);
    assert!(!a.auto_approve);
}

#[test]
fn skip_start_is_persistent_reversible_and_separate_from_step_approval() {
    let file = std::env::temp_dir().join(format!(
        "desk-prompt-test-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let setup = || {
        let (ctx, mut a) = create();
        a.start_prompt = StartPrompt::load(file.clone());
        a.sharing.file = file.with_extension("consent.json");
        assert!(a.sharing.save(&a.model));
        a.windows[0].app = "FixtureApp".into();
        a.active = Some(10);
        a.operate = true;
        a.task = "模拟发送".into();
        render(&ctx, &mut a, vec![]);
        (ctx, a)
    };
    let (ctx, mut a) = setup();
    assert!(!a.start_prompt.skip);
    let open_and_check = |a: &mut Desk| {
        click_at(&ctx, a, 925., 375.);
        assert!(a.dialog == Dialog::Confirm && !a.start_prompt.draft);
        render(&ctx, a, vec![]);
        click_at(&ctx, a, 333., 481.);
        assert!(a.start_prompt.draft && !a.start_prompt.skip);
    };
    open_and_check(&mut a);
    click_at(&ctx, &mut a, 544., 481.);
    assert!(a.run.is_none() && !file.exists() && !a.start_prompt.draft);
    open_and_check(&mut a);
    click_at(&ctx, &mut a, 665., 481.);
    assert!(a.start_prompt.skip && !a.start_prompt.unsaved && a.run.is_some());
    wait_for_decision_or_end(&ctx, &mut a);
    assert!(a.pending.is_some());
    a.answer_approval(false);
    wait_for_decision_or_end(&ctx, &mut a);

    let (ctx, mut restarted) = setup();
    assert!(restarted.start_prompt.skip && !restarted.auto_approve);
    click_at(&ctx, &mut restarted, 925., 375.);
    assert!(restarted.dialog == Dialog::None && restarted.run.is_some());
    wait_for_decision_or_end(&ctx, &mut restarted);
    assert!(restarted.pending.is_some());
    restarted.answer_approval(false);
    wait_for_decision_or_end(&ctx, &mut restarted);
    click_at(&ctx, &mut restarted, 480., 96.);
    assert!(!restarted.start_prompt.skip && !setup().1.start_prompt.skip);
    click_at(&ctx, &mut restarted, 925., 375.);
    assert!(restarted.dialog == Dialog::Confirm && restarted.run.is_none());
    fs::write(&file, br#"{"skip_start_prompt":"true"}"#).unwrap();
    assert!(!StartPrompt::load(file.clone()).skip);
    assert!(restarted.sharing.clear());
    fs::remove_file(file).unwrap();
}

#[test]
fn sharing_requires_a_matching_recipient_and_is_revocable() {
    let (ctx, mut a) = create();
    a.sharing.file = std::env::temp_dir().join(format!(
        "desk-consent-test-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    a.active = Some(10);
    a.task = "模拟画面".into();
    a.start_prompt.skip = true;
    a.auto_approve = true;
    click_at(&ctx, &mut a, 925., 375.);
    assert!(a.dialog == Dialog::Share(Act::Analyze) && a.run.is_none());
    assert!(!a.sharing.remember);
    a.sharing.remember = true;
    render(
        &ctx,
        &mut a,
        vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    assert!(a.dialog == Dialog::None && !a.sharing.file.exists() && a.run.is_none());
    a.operate = true;
    a.windows[0].app = "FixtureApp".into();
    a.auto_approve = false;
    a.begin(&ctx, Act::Operate);
    assert!(a.dialog == Dialog::Share(Act::Operate) && !a.sharing.remember);
    for _ in 0..3 {
        render(&ctx, &mut a, vec![]);
    }
    click_at(&ctx, &mut a, 675., 498.);
    assert!(a.run.is_some() && !a.sharing.file.exists());
    wait_for_decision_or_end(&ctx, &mut a);
    assert!(a.pending.is_some());
    a.answer_approval(false);
    wait_for_decision_or_end(&ctx, &mut a);
    a.begin(&ctx, Act::Operate);
    assert!(a.dialog == Dialog::Share(Act::Operate) && !a.sharing.remember);
    for _ in 0..3 {
        render(&ctx, &mut a, vec![]);
    }
    click_at(&ctx, &mut a, 318., 415.);
    assert!(a.sharing.remember);
    click_at(&ctx, &mut a, 675., 498.);
    assert!(a.run.is_some() && a.sharing.includes(&a.model));
    wait_for_decision_or_end(&ctx, &mut a);
    a.answer_approval(false);
    wait_for_decision_or_end(&ctx, &mut a);
    let mut qwen = Model::new(1);
    assert!(!a.sharing.includes(&qwen));
    assert!(a.sharing.save(&qwen));
    qwen.region = 1;
    assert!(!a.sharing.includes(&qwen));
    qwen.region = 0;
    qwen.id = "different".into();
    assert!(!a.sharing.includes(&qwen));
    qwen.id = a.model.id.clone();
    assert!(!a.sharing.includes(&qwen));
    assert!(a.sharing.includes(&a.model));
    click_at(&ctx, &mut a, 410., 31.);
    click_at(&ctx, &mut a, 245., 95.);
    assert!(a.settings && !a.sharing.file.exists() && !a.sharing.includes(&a.model));
    fs::write(&a.sharing.file, b"[{},true]").unwrap();
    assert!(!a.sharing.includes(&a.model));
    assert!(a.sharing.clear());
}
