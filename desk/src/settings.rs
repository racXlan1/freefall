use super::*;

impl Desk {
    pub(super) fn vision_for(&self, id: &str) -> Option<bool> {
        self.vision[id]
            .as_bool()
            .or_else(|| catalog::vision(self.draft.provider(), id))
    }
    pub fn settings_ui(&mut self, ui: &mut Ui, left: Rect, r: Rect) {
        let free = self.run.is_none();
        let p = ui.painter().clone();
        let x = left.left() + 20.;
        text(&p, x, left.top() + 31., "模型服务", strong(17.), INK);
        if button(
            ui,
            "clear_sharing",
            rect(left.right() - 139., left.top() + 16., 126., 30.),
            "清除共享授权",
            "",
            "link",
            free && self.dialog == Dialog::None,
        ) {
            if self.sharing.clear() {
                self.set_notice(
                    "已清除所有模型的共享授权。下次共享应用画面时会重新询问。",
                    false,
                );
            } else {
                self.set_notice(
                    "无法清除本机共享授权，请检查 consent.json 的写入权限。",
                    true,
                );
            }
        }
        for (i, (provider, name, _)) in SERVICES.iter().enumerate() {
            let boxr = rect(
                left.left() + 14.,
                left.top() + 62. + i as f32 * 76.,
                left.width() - 28.,
                68.,
            );
            let selected = self.draft.vendor == i;
            let resp = click(ui, ("svc", i), boxr, free);
            if selected {
                panel(&p, boxr, 10, SOFT, rgb(205, 220, 255));
            } else if resp.hovered() {
                p.rect_filled(boxr, 10, HOVER);
            }
            let tile = rect(boxr.left() + 12., boxr.center().y - 17., 34., 34.);
            let (color, initial, subtitle) = match *provider {
                "deepseek" => (rgb(52, 105, 238), "D", "DeepSeek API"),
                "qwen" => (rgb(115, 78, 226), "Q", "阿里云百炼 · Qwen"),
                "openai" => (rgb(25, 43, 47), "G", "GPT · Responses API"),
                "openrouter" => (rgb(16, 119, 145), "R", "多模型路由"),
                _ => (QUIET, "?", *provider),
            };
            p.rect_filled(tile, 10, color);
            middle(&p, tile, initial, strong(19.), WHITE);
            let offset = boxr.left() + 58.;
            text(
                &p,
                offset,
                boxr.center().y - 10.,
                name,
                strong(16.),
                if selected { BLUE } else { INK },
            );
            text(
                &p,
                offset,
                boxr.center().y + 12.,
                subtitle,
                font(13.),
                QUIET,
            );
            if self.model.vendor == i {
                glyph(
                    &p,
                    pos2(boxr.right() - 21., boxr.center().y),
                    "check",
                    17.,
                    BLUE,
                );
            }
            if resp.clicked() && free && !selected {
                self.draft = if self.model.vendor == i {
                    self.model.clone()
                } else {
                    Model::new(i)
                };
                self.reset_settings(ui.ctx());
            }
        }
        let footer = left.bottom() - 102.;
        hline(&p, x, footer, left.width() - 40.);
        glyph(&p, pos2(x + 9., footer + 26.), "lock", 17., QUIET);
        text(
            &p,
            x + 25.,
            footer + 26.,
            "密钥保存在本机",
            strong(14.),
            BODY,
        );
        let mut local = child(
            ui,
            "localkeys",
            rect(x, footer + 44., left.width() - 38., 54.),
        );
        local.add(
            Label::new(
                RichText::new("新密钥由 Windows 为当前用户加密，按服务商和地域分开保存。")
                    .font(font(13.))
                    .color(QUIET),
            )
            .wrap(),
        );
        let gap = if r.width() < 600. { 24. } else { 34. };
        let x = r.left() + gap;
        let w = r.width() - gap * 2.;
        let tall = r.height() > 565.;
        let stride = if tall { 121. } else { 102. };
        let header = r.top() + if tall { 36. } else { 29. };
        text(&p, x, header, self.draft.name(), strong(23.), INK);
        if self.draft.vendor == 1 {
            for (i, (_, label)) in REGIONS.iter().enumerate() {
                let b = rect(x + w - 208. + i as f32 * 70., header - 16., 66., 32.);
                let a = click(ui, ("region", i), b, free);
                let sel = i == self.draft.region;
                panel(
                    &p,
                    b,
                    8,
                    if sel { SOFT } else { WHITE },
                    if sel { BLUE } else { LINE },
                );
                middle(&p, b, label, font(13.5), if sel { BLUE } else { BODY });
                if free && !sel && a.clicked() {
                    self.draft.region = i;
                    self.reset_settings(ui.ctx());
                }
            }
        } else {
            let active = self.draft.vendor == self.model.vendor;
            let tb = rect(x + w - 92., header - 14., 92., 28.);
            panel(
                &p,
                tb,
                14,
                if active { rgb(228, 247, 239) } else { SIDE },
                Color32::TRANSPARENT,
            );
            middle(
                &p,
                tb,
                if active {
                    "当前服务"
                } else {
                    "尚未切换"
                },
                strong(13.),
                if active { GREEN } else { QUIET },
            );
        }
        let openrouter = self.draft.provider() == "openrouter";
        let host = match self.draft.vendor {
            1 => [
                "dashscope.aliyuncs.com",
                "dashscope-intl.aliyuncs.com",
                "dashscope-us.aliyuncs.com",
            ][self.draft.region],
            2 => "api.openai.com",
            3 => "openrouter.ai/api/v1",
            _ => "api.deepseek.com",
        };
        text(&p, x, header + 30., host, font(14.), QUIET);
        let y = header + if tall { 84. } else { 64. };
        text(&p, x, y, "API Key", strong(16.), INK);
        let key_src = match self.source.as_str() {
            "system" => "已读取系统密钥",
            "saved" => "已加密保存",
            "missing" => "未填写",
            _ => "正在检查…",
        };
        text(
            &p,
            x + 76.,
            y,
            key_src,
            font(13.),
            if self.source == "missing" {
                ORANGE
            } else {
                QUIET
            },
        );
        if self.source == "saved"
            && button(
                ui,
                "remove",
                rect(x + w - 87., y - 14., 87., 27.),
                "移除密钥",
                "",
                "link",
                free,
            )
        {
            self.dialog = Dialog::Clear;
        }
        let key_hint = if self.source == "missing" {
            "粘贴此服务的 API Key"
        } else {
            "留空使用现有密钥，粘贴新密钥可替换"
        };
        let keyid = format!("secret-{}-{}", self.draft.vendor, self.draft.region);
        let changed = edit(
            ui,
            &keyid,
            rect(x, y + 19., w - 119., 41.),
            &mut self.key,
            key_hint,
            Field::Secret,
            free,
        )
        .changed();
        if changed {
            // The OpenRouter catalog is public. Filling in the key after
            // picking a model must not discard the model's image metadata.
            if !openrouter {
                self.choices.clear();
                self.vision = Value::Null;
            }
            self.notice.clear();
        }
        let has_key =
            !self.key.trim().is_empty() || matches!(self.source.as_str(), "system" | "saved");
        let fetching = matches!(self.run, Some((Act::Models, _)));
        if button(
            ui,
            "get",
            rect(x + w - 109., y + 19., 109., 41.),
            if fetching {
                "获取中"
            } else {
                "获取模型"
            },
            "refresh",
            "outline",
            free && (openrouter || has_key),
        ) {
            self.begin(ui.ctx(), Act::Models);
        }
        let keytip = if openrouter {
            "可直接获取公开列表。测试和运行需要 OpenRouter 密钥。"
        } else if self.draft.vendor == 1 {
            "请选择和 API Key 对应的地域。获取模型不会保存密钥。"
        } else {
            "获取模型只查询可用列表。新密钥在你确认保存后生效。"
        };
        clipped(&p, rect(x, y + 63., w, 24.), keytip, font(13.), QUIET);
        let my = y + stride;
        text(&p, x, my, "模型", strong(16.), INK);
        let vid = self.vision_for(self.draft.id.trim());
        let (tag, color) = match vid {
            Some(true) => ("支持图像输入", GREEN),
            Some(false) if openrouter => ("不支持图片输入或文字输出", RED),
            Some(false) => ("不支持图像输入", RED),
            None => ("图像能力待验证", QUIET),
        };
        text(&p, x + 53., my, tag, font(13.), color);
        let model_id = format!("model-{}-{}", self.draft.vendor, self.draft.region);
        if edit(
            ui,
            &model_id,
            rect(x, my + 19., w - 119., 41.),
            &mut self.draft.id,
            if openrouter {
                "输入 provider/model 或从列表选择"
            } else {
                "输入模型 ID 或从列表选择"
            },
            Field::Model,
            free,
        )
        .changed()
        {
            self.notice.clear();
        }
        if button(
            ui,
            "pick",
            rect(x + w - 109., my + 19., 109., 41.),
            "选择模型",
            "down",
            "outline",
            free && (openrouter || has_key || !self.choices.is_empty()),
        ) {
            if self.choices.is_empty() {
                self.begin(ui.ctx(), Act::Models)
            } else {
                self.query.clear();
                self.dialog = Dialog::Models;
            }
        }
        clipped(
            &p,
            rect(x, my + 63., w, 24.),
            if openrouter {
                "使用完整 ID。任务和画面会经 OpenRouter 转发给模型提供商。"
            } else {
                "可手动填写模型 ID。分析窗口需要模型支持图片输入。"
            },
            font(13.),
            QUIET,
        );
        let reserve = rect(x, my + stride - 4., w, if tall { 59. } else { 48. });
        panel(&p, reserve, 9, SIDE, LINE);
        text(
            &p,
            x + 16.,
            reserve.center().y,
            "思考强度",
            strong(14.),
            QUIET,
        );
        text(
            &p,
            x + 107.,
            reserve.center().y,
            "沿用 Freefall 默认设置",
            font(14.),
            QUIET,
        );
        p.text(
            pos2(reserve.right() - 16., reserve.center().y),
            Align2::RIGHT_CENTER,
            "暂不可调",
            font(13.),
            QUIET,
        );
        let bottom = r.bottom() - if tall { 79. } else { 66. };
        let msg_rect = rect(x, reserve.bottom() + 9., w, bottom - reserve.bottom() - 13.);
        let mut msgui = child(ui, "notice_area", msg_rect);
        ScrollArea::vertical()
            .id_salt("notice")
            .show(&mut msgui, |u| {
                u.add(
                    Label::new(
                        RichText::new(&self.notice)
                            .font(font(14.))
                            .color(if self.problem { RED } else { BODY }),
                    )
                    .wrap(),
                );
            });
        hline(&p, x, bottom, w);
        let by = bottom + if tall { 17. } else { 12. };
        let enabled = free && has_key && self.draft.valid() && vid != Some(false);
        if button(
            ui,
            "back",
            rect(x, by, 87., 41.),
            "回工作台",
            "",
            "link",
            free,
        ) {
            self.page(ui.ctx(), false);
        }
        if free {
            if button(
                ui,
                "test",
                rect(x + w - 274., by, 123., 41.),
                "测试连接",
                "test",
                "outline",
                enabled,
            ) {
                self.dialog = Dialog::Test;
            }
            if button(
                ui,
                "save",
                rect(x + w - 139., by, 139., 41.),
                "保存并使用",
                "check",
                "main",
                enabled,
            ) {
                if self.key.trim().is_empty() {
                    self.apply();
                } else {
                    self.begin(ui.ctx(), Act::Save);
                }
            }
        } else if button(
            ui,
            "cancel",
            rect(x + w - 131., by, 131., 41.),
            "停止请求",
            "stop",
            "danger",
            !matches!(self.run, Some((Act::Clear | Act::Save | Act::Status, _))),
        ) && let Some((_, run)) = &mut self.run
        {
            run.stop();
        }
    }
    pub fn popup(&mut self, ctx: &Context) {
        let dialog = self.dialog;
        let mut dismiss = false;
        let mut accept = false;
        let frame = Frame::new()
            .inner_margin(24)
            .corner_radius(16)
            .fill(WHITE)
            .stroke(Stroke::new(1., LINE));
        let modal=Modal::new(Id::new("desk_dialog")).frame(frame).backdrop_color(Color32::from_black_alpha(80)).show(ctx,|ui|{
            let list=dialog==Dialog::Models;
            let width=if list{488.}else{427.};
            ui.set_width(width);
            let (title,go)=match dialog{
                Dialog::Models if self.draft.provider()=="openrouter"=>("选择 OpenRouter 模型",""),
                Dialog::Models=>("选择模型",""),
                Dialog::Confirm=>("确认后台操作","开始操作"),
                Dialog::Test=>("测试模型连接",if self.key.trim().is_empty(){"开始测试"}else{"保存并测试"}),
                _=>("移除本地密钥","确认移除")
            };
            let (header,_)=ui.allocate_exact_size(vec2(width,34.),Sense::hover());
            text(ui.painter(),header.left(),header.center().y,title,strong(20.),INK);
            let quit=rect(header.right()-28.,header.top(),28.,30.);
            glyph(ui.painter(),quit.center(),"close",18.,QUIET);
            dismiss=click(ui,"dismiss",quit,true).clicked();
            ui.add_space(7.);
            if list{
                let (bar,_)=ui.allocate_exact_size(vec2(width,38.),Sense::hover());
                edit(ui,"filter_models",bar,&mut self.query,"搜索模型 ID",Field::Search,true);
                ui.add_space(8.);
                let mut picked=None;
                let filter=self.query.trim().to_lowercase();
                let list_height=(self.choices.len() as f32*45.).clamp(98.,(ctx.content_rect().height()-239.).clamp(205.,362.));
                ScrollArea::vertical().max_height(list_height).auto_shrink([false,false]).show(ui,|u|{
                    let mut found=false;
                    for m in &self.choices{
                        if !m.to_lowercase().contains(&filter){continue}
                        found=true;
                        let v=self.vision_for(m);
                        let (row,resp)=u.allocate_exact_size(vec2(u.available_width()-4.,39.),if v==Some(false){Sense::hover()}else{Sense::click()});
                        let p=u.painter();
                        if m==&self.draft.id||resp.hovered(){p.rect_filled(row,7,if m==&self.draft.id{SOFT}else{SIDE});}
                        clipped(p,row.shrink2(vec2(10.,2.)).with_max_x(row.right()-96.),m,font(14.5),if v==Some(false){QUIET}else{INK});
                        let (tag,c)=match v{Some(true)=>("支持图像",GREEN),Some(false) if self.draft.provider()=="openrouter"=>("不适用",QUIET),Some(false)=>("不支持图像",QUIET),None=>("待验证",QUIET)};
                        middle(p,rect(row.right()-86.,row.top(),85.,39.),tag,font(13.),c);
                        if resp.clicked()&&v!=Some(false){picked=Some(m.clone());}
                        resp.on_hover_cursor(if v==Some(false){CursorIcon::NotAllowed}else{CursorIcon::PointingHand}).on_hover_text(m);
                    }
                    if !found {u.label("未找到匹配模型。你可以返回设置手动填写模型 ID。");}
                });
                if let Some(m)=picked{
                    self.draft.id=m;
                    let need_key=self.draft.provider()=="openrouter" && self.key.trim().is_empty() && self.source!="saved";
                    self.set_notice(if need_key {"已选择模型。填写 OpenRouter 密钥后即可测试或保存。"} else {"已选择模型。点击「保存并使用」切换工作台模型。"},false);
                    dismiss=true;
                }
                ui.add_space(6.);
                let hint = if self.draft.provider()=="openrouter" {
                    "需要图片输入和文字输出。选好模型后，可用「测试连接」验证调用权限。"
                } else {
                    "图片能力未标明的模型，可用模拟画面测试。"
                };
                ui.label(RichText::new(hint).font(font(13.)).color(QUIET));
            }else{
                let message=match dialog{
                    Dialog::Confirm=>format!("将把 {} 的窗口画面和任务发送给 {}。同一进程的多个窗口可能一起共享。\n\n此模式会实际点击和输入。请保持目标可见且无遮挡，连按两次 Esc 或点击「停止任务」可中止。",self.target().map(|w|friendly(&w.app)).unwrap_or("目标应用"),self.model.name()),
                    Dialog::Test=>format!("用 {} 的 {} 识别一张内置测试图。不会截取桌面，可能产生少量 API 费用。{}",self.draft.name(),self.draft.id,if self.key.trim().is_empty(){""}else{"本次会加密保存新密钥并切换模型。"}),
                    _=>format!("只移除 Freefall Desk 保存的 {} 密钥，不会修改系统环境变量或撤销服务商账号中的密钥。",self.draft.name())};
                ui.add(Label::new(RichText::new(message).color(BODY).font(font(15.))).wrap());
                if dialog==Dialog::Confirm{
                    ui.add_space(10.);
                    let (permissions, color) = if self.auto_approve {
                        ("已开启自动同意全部。发送、删除、付款等操作不会再弹窗确认，直到取消勾选或退出程序。", ORANGE)
                    } else {
                        ("遇到需要二次确认的操作，任务将暂停并弹窗询问。", BODY)
                    };
                    ui.add(Label::new(RichText::new(permissions).color(color).font(strong(14.))).wrap());
                    ui.add_space(6.);
                    Frame::new().fill(SIDE).corner_radius(7).inner_margin(12).show(ui,|u|{
                        u.set_width(width-24.);
                        ScrollArea::vertical().max_height(112.).show(u,|u|{u.add(Label::new(&self.task).wrap());});
                    });
                }
                ui.add_space(18.);
                let (actions,_)=ui.allocate_exact_size(vec2(width,41.),Sense::hover());
                if dialog == Dialog::Confirm {
                    let row = rect(actions.left(),actions.top()+4.,190.,33.);
                    let mut opt = child(ui,"remember_start_prompt",row);
                    opt.spacing_mut().icon_width=17.;
                    opt.spacing_mut().icon_spacing=6.;
                    let check=&mut opt.visuals_mut().widgets.inactive;
                    check.bg_stroke=Stroke::new(1.,if self.start_prompt.draft {BLUE} else {QUIET});
                    check.bg_fill=if self.start_prompt.draft {BLUE} else {WHITE};
                    check.weak_bg_fill=check.bg_fill;
                    check.fg_stroke.color=WHITE;
                    opt.add(Checkbox::new(&mut self.start_prompt.draft,
                        RichText::new("不再提示").font(font(14.)).color(BODY)))
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("跳过后台操作启动提示。可在「新任务」旁恢复启动提示。\n不影响画面共享授权和执行中的二次确认。");
                }
                dismiss|=button(ui,"cancel_dialog",rect(actions.right()-225.,actions.top(),88.,40.),"取消","","outline",true);
                accept=button(ui,"accept_dialog",rect(actions.right()-125.,actions.top(),125.,40.),go,"",if dialog==Dialog::Clear{"danger"}else{"main"},true);
            }
        });
        if dismiss || modal.should_close() {
            self.start_prompt.draft = false;
            self.dialog = Dialog::None;
            return;
        }
        if accept {
            self.dialog = Dialog::None;
            match dialog {
                Dialog::Confirm => {
                    self.begin(ctx, Act::Operate);
                }
                Dialog::Clear => self.begin(ctx, Act::Clear),
                Dialog::Test => {
                    if self.key.trim().is_empty() {
                        self.begin(ctx, Act::Test)
                    } else {
                        self.save_then_test = true;
                        self.begin(ctx, Act::Save)
                    }
                }
                _ => (),
            }
        }
    }
}
