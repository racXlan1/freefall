//! First-frame consent is independent of both background approval preferences.
use super::*;

#[derive(Default)]
pub(super) struct Sharing {
    pub file: PathBuf,
    pub remember: bool,
    pub failed: bool,
}

impl Sharing {
    // Re-read on each launch so clearing permissions in another Desk window
    // takes effect here too. Missing or malformed entries never grant consent.
    fn recipients(&self) -> Vec<Value> {
        if !self.file.is_absolute() {
            return Vec::new();
        }
        fs::read(&self.file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Vec<Value>>(&bytes).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|v| Model::from_value(v).value() == *v)
            .collect()
    }

    pub fn includes(&self, model: &Model) -> bool {
        self.recipients().contains(&model.value())
    }

    pub fn save(&self, model: &Model) -> bool {
        let mut recipients = self.recipients();
        let value = model.value();
        if !recipients.contains(&value) {
            recipients.push(value);
        }
        self.file.is_absolute()
            && self
                .file
                .parent()
                .is_some_and(|dir| fs::create_dir_all(dir).is_ok())
            && fs::write(&self.file, json!(recipients).to_string()).is_ok()
    }

    pub fn clear(&self) -> bool {
        self.file.is_absolute()
            && match fs::remove_file(&self.file) {
                Ok(()) => true,
                Err(e) => e.kind() == std::io::ErrorKind::NotFound,
            }
    }
}

impl Desk {
    pub(super) fn share_popup(&mut self, ctx: &Context, act: Act) {
        let recipient = if self.model.provider() == "qwen" {
            format!("{} · {}", self.model.name(), REGIONS[self.model.region].1)
        } else {
            self.model.name().to_owned()
        };
        let app = self
            .target()
            .map(|w| friendly(&w.app))
            .unwrap_or("目标应用")
            .to_owned();
        let action = if act == Act::Operate {
            "后台操作"
        } else {
            "画面分析"
        };
        let mut allow = false;
        let mut dismiss = false;
        let frame = Frame::new()
            .inner_margin(24)
            .corner_radius(16)
            .fill(WHITE)
            .stroke(Stroke::new(1., LINE));
        let modal = Modal::new(Id::new("share_recipient")).frame(frame)
            .backdrop_color(Color32::from_black_alpha(80)).show(ctx, |ui| {
                let width = 456.;
                ui.set_width(width);
                let (header, _) = ui.allocate_exact_size(vec2(width, 36.), Sense::hover());
                let y = header.center().y;
                let shield = pos2(header.left() + 17., y);
                ui.painter().circle_filled(shield, 17., SOFT);
                glyph(ui.painter(), shield, "shield", 21., BLUE);
                text(ui.painter(), header.left() + 45., y, "允许共享应用画面？", strong(20.), INK);
                let quit = rect(header.right() - 30., y - 15., 30., 30.);
                glyph(ui.painter(), quit.center(), "close", 18., QUIET);
                dismiss = click(ui, "dismiss_share", quit, true).clicked();
                ui.add_space(9.);
                let (target, response) = ui.allocate_exact_size(vec2(width, 24.), Sense::hover());
                let label = format!("{action}  ·  {app}");
                clipped(ui.painter(), target, &label, strong(15.), INK);
                response.on_hover_text(label);
                ui.add_space(3.);
                ui.label(RichText::new("任务期间，应用画面、可见文字、你的输入和任务文本将发送给以下服务。同一进程的多个窗口可能一起共享。")
                    .font(font(15.)).color(BODY));
                ui.add_space(8.);
                Frame::new().fill(SIDE).corner_radius(9).inner_margin(12).show(ui, |ui| {
                    ui.set_width(width - 24.);
                    ui.label(RichText::new(&recipient).font(strong(15.)).color(INK));
                    ui.add(Label::new(RichText::new(&self.model.id).font(font(14.)).color(BODY)).wrap());
                    if self.model.provider() == "openrouter" {
                        ui.label(RichText::new("OpenRouter 会将这些内容转发给实际处理请求的模型提供商。")
                            .font(font(13.)).color(ORANGE));
                    }
                });
                ui.add_space(11.);
                ui.scope(|ui| {
                    ui.spacing_mut().icon_width = 17.;
                    ui.spacing_mut().icon_spacing = 6.;
                    let check = &mut ui.visuals_mut().widgets.inactive;
                    check.bg_stroke = Stroke::new(1., if self.sharing.remember { BLUE } else { QUIET });
                    check.bg_fill = if self.sharing.remember { BLUE } else { WHITE };
                    check.weak_bg_fill = check.bg_fill;
                    check.fg_stroke.color = WHITE;
                    ui.add(Checkbox::new(&mut self.sharing.remember, RichText::new("记住此模型的共享授权")
                        .font(font(14.)).color(BODY))).on_hover_cursor(CursorIcon::PointingHand);
                });
                let (hint, color) = if self.sharing.failed {
                    ("无法保存授权。取消勾选后可仅允许本次共享。", RED)
                } else {
                    ("记住后，其他应用也能共享给此模型。可在「模型设置」清除授权。", QUIET)
                };
                ui.label(RichText::new(hint).font(font(13.)).color(color));
                ui.add_space(14.);
                let (row, _) = ui.allocate_exact_size(vec2(width, 41.), Sense::hover());
                dismiss |= button(ui, "cancel_share", rect(row.right() - 242., row.top(), 100., 40.), "取消", "", "outline", true);
                allow = button(ui, "allow_share", rect(row.right() - 130., row.top(), 130., 40.),
                    if self.sharing.remember { "允许并记住" } else { "仅允许本次" }, "", "main", true);
            });
        if dismiss || modal.should_close() {
            self.start_prompt.draft = false;
            self.sharing.remember = false;
            self.dialog = Dialog::None;
        } else if allow {
            if self.sharing.remember && !self.sharing.save(&self.model) {
                self.sharing.failed = true;
                return;
            }
            self.sharing.remember = false;
            self.dialog = Dialog::None;
            self.launch(ctx, act);
        }
    }
}
