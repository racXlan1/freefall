#![windows_subsystem = "windows"]
mod approval;
mod catalog;
#[cfg(feature = "qa")]
mod qa;
mod runner;
mod settings;
mod sharing;
#[cfg(test)]
mod ui_tests;
mod view;
mod windows_list;
mod workspace;
use eframe::egui::*;
use runner::Run;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
use view::*;
use windows_list::WindowEntry;

pub const SERVICES: [(&str, &str, &str); 4] = [
    ("deepseek", "DeepSeek", "deepseek-flash"),
    ("qwen", "通义千问", "qwen3.8-flash"),
    ("openai", "OpenAI", "gpt-5.4-mini"),
    ("openrouter", "OpenRouter", "openai/gpt-4o-mini"),
];
const REGIONS: [(&str, &str); 3] = [("cn", "北京"), ("intl", "新加坡"), ("us", "美国")];
const DEFAULT_TURNS: u32 = 30;
const MAX_TURNS: u32 = 999;

#[derive(Clone, PartialEq)]
struct Model {
    vendor: usize,
    region: usize,
    id: String,
}
impl Model {
    fn new(vendor: usize) -> Self {
        Self {
            vendor,
            region: 0,
            id: SERVICES[vendor].2.into(),
        }
    }
    fn provider(&self) -> &'static str {
        SERVICES[self.vendor].0
    }
    fn name(&self) -> &'static str {
        SERVICES[self.vendor].1
    }
    fn valid(&self) -> bool {
        let id = if self.provider() == "openrouter" {
            self.id.strip_prefix('~').unwrap_or(&self.id)
        } else {
            &self.id
        };
        id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
            && self.id.len() <= 256
            && !id.starts_with("sk-")
            && !self.id.contains("://")
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._:/".contains(&b))
    }
    fn path() -> PathBuf {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
            .join("FreefallDesk")
            .join("model.json")
    }
    fn value(&self) -> Value {
        json!({"provider":self.provider(),"model":self.id,"region":REGIONS[self.region].0})
    }
    fn save(&self) -> bool {
        let path = Self::path();
        path.is_absolute()
            && self.valid()
            && fs::create_dir_all(path.parent().unwrap()).is_ok()
            && fs::write(path, self.value().to_string()).is_ok()
    }
    fn load() -> Self {
        let data: Value = fs::read(Self::path())
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or(Value::Null);
        Self::from_value(&data)
    }
    fn from_value(data: &Value) -> Self {
        let Some(vendor) = SERVICES.iter().position(|s| data["provider"] == s.0) else {
            return Self::new(0);
        };
        let mut model = Self::new(vendor);
        model.region = REGIONS
            .iter()
            .position(|r| data["region"] == r.0)
            .unwrap_or(0);
        if let Some(s) = data["model"].as_str() {
            model.id = s.to_owned();
        }
        if model.valid() { model } else { Self::new(0) }
    }
}
#[derive(Debug, PartialEq, Clone, Copy)]
enum Act {
    Status,
    Save,
    Clear,
    Models,
    Test,
    Analyze,
    Operate,
}
impl Act {
    fn is_session(self) -> bool {
        matches!(self, Self::Test | Self::Analyze | Self::Operate)
    }
}
#[derive(Default, PartialEq, Clone, Copy)]
enum Dialog {
    #[default]
    None,
    Confirm,
    Share(Act),
    Models,
    Clear,
    Test,
}
/// Local UI preference only. Never sent to the worker or used to approve a step.
#[derive(Default)]
struct StartPrompt {
    file: PathBuf,
    skip: bool,
    draft: bool,
    unsaved: bool,
}
impl StartPrompt {
    fn load(file: PathBuf) -> Self {
        let skip = file.is_absolute()
            && fs::read(&file)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
                .is_some_and(|value| value["skip_start_prompt"] == true);
        Self {
            file,
            skip,
            ..Default::default()
        }
    }

    fn remember(&mut self, skip: bool) {
        self.skip = skip;
        let value = json!({"skip_start_prompt": skip});
        self.unsaved = !(self.file.is_absolute()
            && self
                .file
                .parent()
                .is_some_and(|dir| fs::create_dir_all(dir).is_ok())
            && fs::write(&self.file, value.to_string()).is_ok());
    }
}
#[derive(Default)]
struct Report {
    msg: String,
    state: String,
    caption: String,
}
struct Pending {
    id: String,
    summary: String,
    expires: Instant,
}
impl Pending {
    fn from_event(event: &Value) -> Option<Self> {
        let id = event["id"].as_str()?;
        let summary = event["text"].as_str()?;
        let seconds = event["seconds"].as_u64()?;
        if id.is_empty()
            || id.len() > 128
            || summary.trim().is_empty()
            || !(1..=60).contains(&seconds)
        {
            return None;
        }
        Some(Self {
            id: id.to_owned(),
            summary: summary.to_owned(),
            expires: Instant::now() + Duration::from_secs(seconds),
        })
    }
}
struct Desk {
    logo: TextureHandle,
    settings: bool,
    dialog: Dialog,
    windows: Vec<WindowEntry>,
    icons: HashMap<isize, TextureHandle>,
    loading: Option<Receiver<Vec<WindowEntry>>>,
    active: Option<isize>,
    filter: String,
    task: String,
    operate: bool,
    turn_limit: u32,
    limit_file: PathBuf,
    limit_unsaved: bool,
    start_prompt: StartPrompt,
    sharing: sharing::Sharing,
    // Never persisted. Each task receives a snapshot when it starts.
    auto_approve: bool,
    pending: Option<Pending>,
    report: Report,
    model: Model,
    draft: Model,
    key: String,
    source: String,
    choices: Vec<String>,
    vision: Value,
    query: String,
    notice: String,
    problem: bool,
    save_then_test: bool,
    run: Option<(Act, Run)>,
    copy_at: Option<Instant>,
    #[cfg(feature = "qa")]
    qa: qa::Harness,
}
impl Desk {
    fn new(ctx: &Context) -> Self {
        setup(ctx);
        let logo = ctx.load_texture(
            "Desk",
            ColorImage::from_rgba_unmultiplied([64, 64], &icon_data().rgba),
            TextureOptions::LINEAR,
        );
        let model = Model::new(0);
        let mut app = Self {
            logo,
            settings: false,
            dialog: Dialog::None,
            windows: vec![],
            icons: HashMap::new(),
            loading: None,
            active: None,
            filter: String::new(),
            task: String::new(),
            operate: false,
            turn_limit: DEFAULT_TURNS,
            limit_file: PathBuf::new(),
            limit_unsaved: false,
            start_prompt: StartPrompt::default(),
            sharing: sharing::Sharing::default(),
            auto_approve: false,
            pending: None,
            report: Report::default(),
            model: model.clone(),
            draft: model,
            key: String::new(),
            source: String::new(),
            choices: vec![],
            vision: Value::Null,
            query: String::new(),
            notice: String::new(),
            problem: false,
            save_then_test: false,
            run: None,
            copy_at: None,
            #[cfg(feature = "qa")]
            qa: qa::Harness::default(),
        };
        #[cfg(feature = "qa")]
        if qa::prepare(&mut app, ctx) {
            return app;
        }
        if !cfg!(test) {
            app.model = Model::load();
            app.draft = app.model.clone();
            app.start_prompt = StartPrompt::load(Model::path().with_file_name("prompts.json"));
            app.sharing.file = Model::path().with_file_name("consent.json");
            app.load_turn_limit(Model::path().with_file_name("limits.json"));
            app.refresh(ctx);
        }
        app
    }
    fn load_turn_limit(&mut self, file: PathBuf) {
        self.limit_file = file;
        self.limit_unsaved = false;
        self.turn_limit = self
            .limit_file
            .is_absolute()
            .then(|| fs::read(&self.limit_file).ok())
            .flatten()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|v| v["max_turns"].as_u64())
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| (1..=MAX_TURNS).contains(n))
            .unwrap_or(DEFAULT_TURNS);
    }
    fn save_turn_limit(&mut self) {
        let value = json!({"max_turns": self.turn_limit});
        self.limit_unsaved = !(self.limit_file.is_absolute()
            && self
                .limit_file
                .parent()
                .is_some_and(|dir| fs::create_dir_all(dir).is_ok())
            && fs::write(&self.limit_file, value.to_string()).is_ok());
    }
    fn sync(&mut self, ctx: &Context, mut list: Vec<WindowEntry>) {
        self.icons.clear();
        list.sort_by_key(|w| w.minimized);
        for win in &mut list {
            if let Some((n, bytes)) = win.icon.take() {
                let img = ColorImage::from_rgba_unmultiplied([n, n], &bytes);
                self.icons.insert(
                    win.hwnd,
                    ctx.load_texture(format!("app-{}", win.hwnd), img, TextureOptions::LINEAR),
                );
            }
        }
        if let Some(old) = self.target()
            && !list
                .iter()
                .any(|w| w.hwnd == old.hwnd && w.pid == old.pid && w.app == old.app && !w.minimized)
        {
            self.active = None;
        }
        self.windows = list;
    }
    fn refresh(&mut self, ctx: &Context) {
        if self.loading.is_some() {
            return;
        }
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.loading = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(windows_list::enumerate());
            ctx.request_repaint();
        });
    }
    fn target(&self) -> Option<&WindowEntry> {
        self.windows.iter().find(|w| Some(w.hwnd) == self.active)
    }
    fn set_notice(&mut self, t: &str, bad: bool) {
        self.problem = bad;
        self.notice = t.into();
    }
    fn apply(&mut self) {
        self.model = self.draft.clone();
        let ok = self.model.save();
        self.set_notice(
            if ok {
                "已保存。工作台将使用当前模型。"
            } else {
                "当前会话已切换，未能保存到本机。"
            },
            !ok,
        );
    }
    fn reset_settings(&mut self, ctx: &Context) {
        self.key = String::new();
        self.query.clear();
        self.choices.clear();
        self.vision = Value::Null;
        self.source.clear();
        self.notice.clear();
        self.problem = false;
        self.begin(ctx, Act::Status);
    }
    fn page(&mut self, ctx: &Context, settings: bool) {
        if self.run.is_some() || self.settings == settings {
            return;
        }
        self.settings = settings;
        self.dialog = Dialog::None;
        self.key = String::new();
        if settings {
            self.draft = self.model.clone();
            self.reset_settings(ctx)
        } else {
            self.refresh(ctx);
        }
    }
    fn begin(&mut self, ctx: &Context, act: Act) {
        if self.run.is_some() || self.dialog != Dialog::None {
            return;
        }
        if matches!(act, Act::Analyze | Act::Operate) && !self.sharing.includes(&self.model) {
            self.sharing.remember = false;
            self.sharing.failed = false;
            self.dialog = Dialog::Share(act);
            return;
        }
        self.launch(ctx, act);
    }
    fn launch(&mut self, ctx: &Context, act: Act) {
        if matches!(act, Act::Analyze | Act::Operate) {
            if self.settings
                || self.task.trim().is_empty()
                || self.loading.is_some()
                || self.target().is_none_or(|w| w.minimized)
                || self.operate != (act == Act::Operate)
            {
                self.start_prompt.draft = false;
                self.failed(act, "目标应用已变化，请重新选择要共享的窗口。");
                return;
            }
            if act == Act::Operate && std::mem::take(&mut self.start_prompt.draft) {
                self.start_prompt.remember(true);
            }
        }
        // Only the synthetic fixture can exercise the start flow in a UI test.
        #[cfg(test)]
        if act == Act::Operate
            && self
                .target()
                .is_some_and(|w| w.app == "FixtureApp" && w.pid == 101)
        {
            self.run = Some((
                act,
                Run::fixture(ctx, self.auto_approve, self.turn_limit).unwrap(),
            ));
            return;
        }
        if cfg!(test) {
            assert_eq!(act, Act::Status, "Unexpected operation in headless UI");
            self.source = "missing".into();
            return;
        }
        let mut cfg = if self.settings {
            self.draft.value()
        } else {
            self.model.value()
        };
        if act.is_session() {
            cfg["mode"] = json!(match act {
                Act::Test => "test",
                Act::Operate => "background",
                _ => "dry-run",
            });
            if act != Act::Test {
                let Some(w) = self.target() else { return };
                cfg["consent"] = self.model.value();
                cfg["app"] = json!(w.app);
                cfg["pid"] = json!(w.pid);
                cfg["task"] = json!(self.task.trim());
                cfg["auto_approve"] = json!(act == Act::Operate && self.auto_approve);
                if act == Act::Operate {
                    cfg["max_turns"] = json!(self.turn_limit);
                }
                self.report = Report {
                    msg: "正在准备任务…".into(),
                    state: "progress".into(),
                    caption: format!("{}  ·  {}", friendly(&w.app), self.model.id),
                };
            } else {
                self.set_notice("正在测试模型的图像识别能力…", false);
            }
        } else {
            cfg["op"] = json!(match act {
                Act::Models => "models",
                Act::Save => "save",
                Act::Clear => "clear",
                _ => "status",
            });
            if matches!(act, Act::Save | Act::Models) {
                cfg["key"] = json!(self.key.trim());
            }
            self.set_notice(
                match act {
                    Act::Models => "正在从服务商获取可用模型…",
                    Act::Save => "正在加密并保存密钥…",
                    Act::Clear => "正在移除本应用的密钥…",
                    _ => "",
                },
                false,
            );
        }
        match Run::start(ctx, cfg, act.is_session()) {
            Ok(r) => self.run = Some((act, r)),
            Err(e) => self.failed(
                act,
                &format!(
                    "无法启动 Freefall，请检查安装和进程权限。{}",
                    e.raw_os_error()
                        .map(|n| format!("（系统错误 {n}）"))
                        .unwrap_or_default()
                ),
            ),
        }
    }
    fn failed(&mut self, act: Act, t: &str) {
        self.pending = None;
        self.save_then_test = false;
        if self.settings {
            self.set_notice(t, true)
        } else if act.is_session() {
            self.report.state = "error".into();
            self.report.msg = t.into();
        }
    }
    fn answer_approval(&mut self, approved: bool) {
        let Some(request) = self.pending.take() else {
            return;
        };
        let allow = approved
            && Instant::now() < request.expires
            && self.target().is_some_and(|w| !w.minimized);
        if let Some((Act::Operate, run)) = &mut self.run {
            if run.answer(&request.id, allow).is_err() {
                run.stop();
                self.report.msg = "确认未能送达，正在停止任务…".into();
            } else {
                self.report.msg = if allow {
                    "已允许本步，正在继续…"
                } else {
                    "正在停止任务…"
                }
                .into();
            }
        }
    }
    fn handle(&mut self, ctx: &Context, act: Act, event: Value, elapsed: f32) {
        if act.is_session() {
            let state = event["kind"].as_str().unwrap_or("error");
            let msg = event["text"].as_str().unwrap_or("服务没有返回有效内容。");
            if self.settings {
                self.set_notice(msg, state == "error");
            } else {
                self.report.state = state.into();
                self.report.msg = msg.into();
                if state != "progress" {
                    self.report.caption += &format!("  ·  {elapsed:.1} 秒");
                }
            }
            return;
        }
        if event["ok"] != true {
            self.failed(
                act,
                event["error"].as_str().unwrap_or("操作未完成，请重试。"),
            );
            return;
        }
        self.source = event["source"].as_str().unwrap_or("missing").into();
        match act {
            Act::Models => {
                self.vision = event["vision"].clone();
                self.choices = event["models"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect();
                let provider = self.draft.provider();
                let meta = &self.vision;
                self.choices.sort_by_cached_key(|s| {
                    (
                        match meta[s].as_bool().or_else(|| catalog::vision(provider, s)) {
                            Some(true) => 0,
                            None => 1,
                            Some(false) => 2,
                        },
                        s.to_ascii_lowercase(),
                    )
                });
                self.set_notice(
                    &format!(
                        "已获取 {} 个模型。支持图片输入的模型排在前面。",
                        self.choices.len()
                    ),
                    false,
                );
                self.query.clear();
                self.dialog = Dialog::Models;
            }
            Act::Clear => {
                self.key = String::new();
                self.set_notice("已移除本应用保存的密钥。系统环境变量未改动。", false);
            }
            Act::Save => {
                self.key = String::new();
                self.apply();
                if std::mem::take(&mut self.save_then_test) {
                    self.begin(ctx, Act::Test);
                }
            }
            _ => (),
        }
    }
    fn tick(&mut self, ctx: &Context) {
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Ok(list) => {
                    self.loading = None;
                    self.sync(ctx, list);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.loading = None;
                }
                _ => ctx.request_repaint_after(Duration::from_millis(125)),
            }
        }
        if self
            .copy_at
            .is_some_and(|t| t.elapsed().as_secs_f32() > 1.5)
        {
            self.copy_at = None;
        }
        if let Some((act, r)) = self.run.take() {
            let age = r.since.elapsed().as_secs_f32();
            if r.stopping.is_some_and(|t| t.elapsed().as_secs_f32() > 3.0)
                || age > if act.is_session() { 158.0 } else { 45.0 }
            {
                let stopped = r.stopping.is_some();
                drop(r);
                self.failed(
                    act,
                    if stopped {
                        "已停止任务。"
                    } else {
                        "等待服务超时，请检查连接后重试。"
                    },
                );
                return;
            }
            loop {
                match r.events.try_recv() {
                    Ok(v) => {
                        if v["kind"] == "confirm" {
                            if r.stopping.is_some() {
                                continue;
                            }
                            if act != Act::Operate
                                || self.pending.is_some()
                                || self.target().is_none()
                                || self.settings
                                || self.auto_approve
                                || self.dialog != Dialog::None
                            {
                                self.failed(act, "确认请求与当前任务不一致，已停止。");
                                return;
                            }
                            let Some(request) = Pending::from_event(&v) else {
                                self.failed(act, "无法识别本步操作，已停止任务。");
                                return;
                            };
                            self.pending = Some(request);
                            self.report.msg = "等待你确认下一步操作…".into();
                            ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(
                                UserAttentionType::Informational,
                            ));
                            continue;
                        }
                        let more = v["kind"] == "progress";
                        if !more {
                            self.pending = None;
                        }
                        self.handle(ctx, act, v, age);
                        if !more {
                            return;
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => {
                        self.run = Some((act, r));
                        ctx.request_repaint_after(Duration::from_millis(130));
                        break;
                    }
                    Err(_) => {
                        self.failed(act, "本地服务意外退出，请确认 Freefall 安装完好。");
                        break;
                    }
                }
            }
        }
    }
    fn top(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter();
        let y = r.center().y;
        let free = self.run.is_none();
        p.image(
            self.logo.id(),
            rect(24., y - 17., 34., 34.),
            rect(0., 0., 1., 1.),
            WHITE,
        );
        text(p, 69., y - 1., "Freefall", strong(23.), INK);
        text(p, 158., y, "Desk", font(21.), QUIET);
        for (i, (icon, name)) in [("window", "工作台"), ("settings", "模型设置")]
            .iter()
            .enumerate()
        {
            let active = self.settings == (i == 1);
            let tab = rect(239. + i as f32 * 126., r.top(), 116., r.height());
            let resp = click(ui, ("tab", i), tab, free);
            let col = if active {
                BLUE
            } else if resp.hovered() {
                INK
            } else {
                BODY
            };
            glyph(p, pos2(tab.left() + 20., y), icon, 19., col);
            text(p, tab.left() + 38., y, name, strong(15.), col);
            if active {
                p.rect_filled(
                    rect(tab.left() + 5., r.bottom() - 3., tab.width() - 11., 3.),
                    2,
                    BLUE,
                );
            }
            if free && resp.clicked() {
                self.page(ui.ctx(), i == 1);
            }
        }
        let w = (r.width() - 515.).clamp(172., 250.);
        let current = rect(r.right() - w - 22., y - 17., w, 34.);
        let resp = click(ui, "current_model", current, free && !self.settings)
            .on_hover_text(format!("{}  ·  {}", self.model.name(), self.model.id));
        panel(
            p,
            current,
            8,
            if resp.hovered() { SOFT } else { SIDE },
            LINE,
        );
        glyph(p, pos2(current.left() + 18., y), "spark", 18., BLUE);
        clipped(
            p,
            rect(current.left() + 35., current.top(), w - 62., 34.),
            &self.model.id,
            strong(14.),
            INK,
        );
        glyph(p, pos2(current.right() - 16., y), "down", 13., QUIET);
        if resp.clicked() && free && !self.settings {
            self.page(ui.ctx(), true);
        }
        hline(p, r.left(), r.bottom() - 0.5, r.width());
    }
}
impl eframe::App for Desk {
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.tick(ctx);
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let r = ui.max_rect();
        let h = 64.;
        let side = (r.width() * 0.315).clamp(252., 372.);
        let left = rect(r.left(), r.top() + h, side, r.height() - h);
        let right = rect(left.right(), left.top(), r.width() - side, left.height());
        ui.painter().rect_filled(r, 0, WHITE);
        ui.painter().rect_filled(left, 0, SIDE);
        ui.painter()
            .vline(left.right(), left.y_range(), Stroke::new(1., LINE));
        self.top(ui, rect(r.left(), r.top(), r.width(), h));
        if self.settings {
            self.settings_ui(ui, left, right);
        } else {
            self.workspace(ui, left, right);
        }
        if let Dialog::Share(act) = self.dialog {
            self.share_popup(ui.ctx(), act);
        } else if self.dialog != Dialog::None {
            self.popup(ui.ctx());
        } else if self.pending.is_some() {
            self.approval_popup(ui.ctx());
        }
        #[cfg(feature = "qa")]
        qa::step(self, ui.ctx());
    }
}
fn friendly(app: &str) -> &str {
    match app.to_ascii_lowercase().as_str() {
        "msedge" => "Microsoft Edge",
        "chrome" => "Google Chrome",
        "firefox" => "Firefox",
        "notepad" => "记事本",
        "code" => "Visual Studio Code",
        "explorer" => "文件资源管理器",
        "windowsterminal" => "Windows 终端",
        "wechat" | "weixin" => "微信",
        "wxwork" => "企业微信",
        "winword" => "Word",
        "excel" => "Excel",
        "powerpnt" => "PowerPoint",
        "msedgewebview2" => "Edge WebView2",
        "qtcreator" => "Qt Creator",
        "applicationframehost" => "Windows 应用",
        "calculatorapp" => "计算器",
        _ => app,
    }
}
fn main() -> eframe::Result {
    #[cfg(feature = "qa")]
    if qa::smoke() {
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title(concat!("Freefall Desk  ", env!("CARGO_PKG_VERSION")))
            .with_icon(icon_data())
            .with_inner_size(vec2(1024., 700.))
            .with_min_inner_size(vec2(820., 566.)),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Freefall Desk",
        options,
        Box::new(|cc| Ok(Box::new(Desk::new(&cc.egui_ctx)))),
    )
}
