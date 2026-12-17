//! Developer-only checks. Screenshot mode never enumerates desktop windows.
use super::{Act, Desk, Dialog, Model, Pending, WindowEntry, windows_list};
use eframe::egui::{Context, Event, Plugin, RawInput, UserData, ViewportCommand, vec2};
use serde_json::json;
use std::time::{Duration, Instant};

const PAGES: [&str; 9] = [
    "ui-home.png",
    "ui-settings.png",
    "ui-models.png",
    "ui-confirm.png",
    "ui-auto.png",
    "ui-approval.png",
    "ui-openrouter.png",
    "ui-openrouter-models.png",
    "ui-consent.png",
];

#[derive(Default)]
pub(super) struct Harness {
    started: Option<Instant>,
    page: usize,
    capture_after: Option<Instant>,
}

fn flag(name: &str) -> bool {
    std::env::args_os().skip(1).any(|arg| arg == name)
}

pub(super) fn smoke() -> bool {
    if !flag("--check-windows") || flag("--screens") {
        return false;
    }
    let entries = windows_list::enumerate();
    let count = entries.len();
    let icons = entries.iter().filter(|w| w.icon.is_some()).count();
    let edge = entries.iter().any(|w| w.app.eq_ignore_ascii_case("msedge"));
    println!("windows={count} icons={icons} msedge={edge}");
    true
}

// While the preview is running, discard clicks, pasted text, keyboard
// shortcuts and pointer hover before any interactive controls receive them.
struct PreviewOnly;

impl Plugin for PreviewOnly {
    fn debug_name(&self) -> &'static str {
        "Freefall Desk preview"
    }

    fn input_hook(&mut self, _: &Context, input: &mut RawInput) {
        input
            .events
            .retain(|e| matches!(e, Event::Screenshot { .. }));
        input.modifiers = Default::default();
        input.hovered_files.clear();
        input.dropped_files.clear();
    }
}

pub(super) fn prepare(desk: &mut Desk, ctx: &Context) -> bool {
    if flag("--minimum") {
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(820., 566.)));
    } else if flag("--small") {
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(840., 586.)));
    }
    if !flag("--screens") {
        return false;
    }
    ctx.add_plugin(PreviewOnly);
    desk.qa.started = Some(Instant::now());
    desk.turn_limit = super::DEFAULT_TURNS;
    desk.model = Model::new(0);
    desk.draft = desk.model.clone();
    desk.source = "system".into();
    let windows = [
        ("msedge", "产品设计规范 - Microsoft Edge"),
        ("notepad", "项目笔记.txt - 记事本"),
        ("explorer", "下载 - 文件资源管理器"),
        ("qtcreator", "main.cpp - Demo - Qt Creator"),
        ("Weixin", "微信"),
        ("WindowsTerminal", "PowerShell"),
        ("CalculatorApp", "计算器"),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (app, title))| WindowEntry {
        app: app.into(),
        title: title.into(),
        pid: 100 + i as u32,
        hwnd: 1 + i as isize,
        count: if i == 0 { 2 } else { 1 },
        minimized: app == "CalculatorApp",
        icon: None,
    })
    .collect();
    desk.sync(ctx, windows);
    desk.active = Some(1);
    show_page(desk, ctx);
    true
}

fn show_page(desk: &mut Desk, ctx: &Context) {
    // Set state directly. Navigating with Desk::page would request real data.
    desk.settings = matches!(desk.qa.page, 1 | 2 | 6 | 7);
    desk.dialog = Dialog::None;
    desk.pending = None;
    match desk.qa.page {
        0 | 1 => {}
        2 => desk.handle(
            ctx,
            Act::Models,
            json!({
                "ok": true, "source": "system",
                "models": ["deepseek-flash", "deepseek-v4-pro"],
                "vision": {"deepseek-flash": true, "deepseek-v4-pro": false}
            }),
            0.0,
        ),
        3 => {
            desk.operate = true;
            desk.start_prompt.skip = false;
            desk.task = "在当前页面查找配色规范，整理主色和辅助色的色值。".into();
            desk.dialog = Dialog::Confirm;
        }
        4 => {
            desk.start_prompt.skip = true;
            desk.auto_approve = true;
            desk.task = "在当前页面的搜索框中输入“配色规范”，输入后停下。".into();
        }
        5 => {
            desk.auto_approve = false;
            desk.pending = Some(Pending {
                id: "preview".into(),
                summary: "type \"配色规范\"".into(),
                expires: Instant::now() + Duration::from_secs(55),
            });
        }
        6 => {
            desk.draft = Model::new(3);
            desk.source = "saved".into();
            desk.choices.clear();
            desk.vision = json!({"openai/gpt-4o-mini": true});
            desk.notice.clear();
        }
        7 => desk.handle(
            ctx,
            Act::Models,
            json!({
                "ok": true, "source": "saved",
                "models": [
                    "openai/gpt-4o-mini",
                    "sample/experimental-vision-language-model-long-identifier:free",
                    "google/gemini-2.5-flash",
                    "sample/text-only",
                    "sample/new-model"
                ],
                "vision": {
                    "openai/gpt-4o-mini": true,
                    "google/gemini-2.5-flash": true,
                    "sample/experimental-vision-language-model-long-identifier:free": true,
                    "sample/text-only": false
                }
            }),
            0.0,
        ),
        8 => {
            desk.model = Model::new(3);
            desk.operate = false;
            desk.dialog = Dialog::Share(Act::Analyze);
        }
        _ => {
            desk.qa.started = None;
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
    }
    // Allow the first layout pass, viewport resize and modal fade to finish.
    desk.qa.capture_after = Some(Instant::now() + Duration::from_millis(350));
    ctx.request_repaint();
}

pub(super) fn step(desk: &mut Desk, ctx: &Context) {
    let Some(started) = desk.qa.started else {
        return;
    };
    if started.elapsed() >= Duration::from_secs(20) {
        eprintln!(
            "Preview timed out while waiting for {}",
            PAGES[desk.qa.page]
        );
        desk.qa.started = None;
        ctx.send_viewport_cmd(ViewportCommand::Close);
        return;
    }
    ctx.request_repaint_after(Duration::from_millis(25));
    let page = desk.qa.page;
    if let Some(ready) = desk.qa.capture_after {
        if Instant::now() >= ready {
            desk.qa.capture_after = None;
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(UserData::new(page)));
        }
        return;
    }
    let frame = ctx.input(|i| {
        i.events.iter().find_map(|event| match event {
            Event::Screenshot {
                user_data, image, ..
            } if user_data.data.as_ref()?.downcast_ref::<usize>() == Some(&page) => {
                Some(image.clone())
            }
            _ => None,
        })
    });
    let Some(frame) = frame else { return };
    let rgba: Vec<_> = frame
        .pixels
        .iter()
        .flat_map(|p| p.to_srgba_unmultiplied())
        .collect();
    if let Err(error) = image::save_buffer(
        PAGES[page],
        &rgba,
        frame.width() as u32,
        frame.height() as u32,
        image::ColorType::Rgba8,
    ) {
        eprintln!("Cannot save {}: {error}", PAGES[page]);
        desk.qa.started = None;
        ctx.send_viewport_cmd(ViewportCommand::Close);
        return;
    }
    desk.qa.page += 1;
    show_page(desk, ctx);
}
