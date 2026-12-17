//! One prompt per live Freefall confirmation. Keep focus and scroll state
//! isolated so that a new request never inherits the previous decision.
use super::*;

fn action_label(summary: &str) -> &'static str {
    let mut parts = summary.split_whitespace();
    match (parts.next(), parts.next()) {
        (Some("press"), Some("enter" | "return")) => "按下回车键，可能发送消息或提交表单",
        (Some("press"), Some(s)) if s.starts_with('#') => "激活控件",
        (Some("press"), _) => "按下按键",
        (Some("type"), _) => "输入文字",
        (Some("click"), _) => "点击目标位置",
        _ => "即将执行的操作",
    }
}

impl Desk {
    pub(super) fn approval_popup(&mut self, ctx: &Context) {
        let Some(request) = self.pending.as_ref() else {
            return;
        };
        let left = request.expires.saturating_duration_since(Instant::now());
        if left.is_zero() {
            self.answer_approval(false);
            return;
        }
        ctx.request_repaint_after(left.min(Duration::from_millis(250)));
        let target = self
            .target()
            .map(|w| format!("{}  ·  {}.exe  ·  PID {}", friendly(&w.app), w.app, w.pid));
        let frame = Frame::new()
            .inner_margin(24)
            .corner_radius(16)
            .fill(WHITE)
            .stroke(Stroke::new(1., LINE));
        let mut deny = false;
        let mut allow = false;
        let modal = Modal::new(Id::new(("step_approval", &request.id)))
            .frame(frame)
            .backdrop_color(Color32::from_black_alpha(80))
            .show(ctx, |ui| {
                let width = 456.;
                ui.set_width(width);
                let (header, _) = ui.allocate_exact_size(vec2(width, 36.), Sense::hover());
                let y = header.center().y;
                let shield = pos2(header.left() + 17., y);
                ui.painter().circle_filled(shield, 17., rgb(255, 243, 226));
                glyph(ui.painter(), shield, "shield", 21., ORANGE);
                text(
                    ui.painter(),
                    header.left() + 45.,
                    y,
                    "确认这一步操作",
                    strong(20.),
                    INK,
                );
                let quit = rect(header.right() - 30., y - 15., 30., 30.);
                let close = click(ui, "close_approval", quit, true);
                glyph(
                    ui.painter(),
                    quit.center(),
                    "close",
                    18.,
                    if close.hovered() { INK } else { QUIET },
                );
                deny = close.clicked();
                close.on_hover_text("拒绝并停止任务");

                ui.add_space(6.);
                let (app, response) = ui.allocate_exact_size(vec2(width, 24.), Sense::hover());
                let name = target.as_deref().unwrap_or("目标应用不可用");
                glyph(
                    ui.painter(),
                    app.left_center() + vec2(9., 0.),
                    "window",
                    17.,
                    QUIET,
                );
                clipped(
                    ui.painter(),
                    app.with_min_x(app.left() + 25.),
                    name,
                    font(14.),
                    BODY,
                );
                response.on_hover_text(name);
                ui.add_space(3.);
                Frame::new()
                    .fill(SIDE)
                    .corner_radius(9)
                    .inner_margin(14)
                    .show(ui, |ui| {
                        ui.set_width(width - 28.);
                        ui.label(
                            RichText::new(action_label(&request.summary))
                                .font(font(13.))
                                .color(QUIET),
                        );
                        ScrollArea::vertical()
                            .max_height(170.)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.add(
                                    Label::new(
                                        RichText::new(&request.summary).font(font(16.)).color(INK),
                                    )
                                    .wrap()
                                    .selectable(true),
                                );
                            });
                    });
                ui.add_space(5.);
                ui.label(
                    RichText::new("请核对目标和操作内容。本次只授权这一步，拒绝将停止整个任务。")
                        .font(font(13.5))
                        .color(BODY),
                );
                ui.add_space(13.);
                let (row, _) = ui.allocate_exact_size(vec2(width, 41.), Sense::hover());
                let seconds = left.as_secs_f64().ceil() as u64;
                text(
                    ui.painter(),
                    row.left(),
                    row.center().y,
                    &format!("{seconds} 秒后自动拒绝"),
                    font(13.),
                    if seconds <= 10 { RED } else { QUIET },
                );
                deny |= button(
                    ui,
                    "deny_approval",
                    rect(row.right() - 240., row.top(), 114., 40.),
                    "拒绝并停止",
                    "",
                    "outline",
                    true,
                );
                allow = button(
                    ui,
                    "accept_approval",
                    rect(row.right() - 114., row.top(), 114., 40.),
                    "允许本步",
                    "",
                    "main",
                    target.is_some(),
                );
            });
        if deny || modal.should_close() {
            self.answer_approval(false);
        } else if allow {
            self.answer_approval(true);
        }
    }
}
