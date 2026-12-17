use super::*;
impl Desk {
    fn turn_picker(&mut self, ui: &mut Ui, center: Pos2) {
        let enabled = self.run.is_none() && self.dialog == Dialog::None && self.pending.is_none();
        let hint = format!(
            "可输入 1 到 {MAX_TURNS} 的整数，或用上下键调整。\n每轮模型回复可含多个动作。任务最长 120 秒，重复操作会自动停止。"
        );
        let p = ui.painter().clone();
        let row = Rect::from_center_size(center, vec2(94., 29.));
        let fg = if self.limit_unsaved {
            ORANGE
        } else if enabled {
            BODY
        } else {
            QUIET
        };
        let hint = if self.limit_unsaved {
            format!("未能保存轮次设置，本次启动仍然有效。\n{hint}")
        } else {
            hint
        };
        text(&p, row.left() - 33., center.y, "最多", font(13.), fg);
        text(&p, row.right() + 6., center.y, "轮", font(13.), fg);
        panel(&p, row, 7, SIDE, EDGE);

        let previous = self.turn_limit;
        let area = Rect::from_center_size(center, vec2(40., 27.));
        let mut field = ui.new_child(
            UiBuilder::new()
                .id_salt("turn_limit")
                .max_rect(area)
                .layout(Layout::centered_and_justified(Direction::LeftToRight)),
        );
        field.set_clip_rect(area.intersect(ui.clip_rect()));
        field.spacing_mut().interact_size = area.size();
        field.spacing_mut().button_padding = vec2(2., 1.);
        let style = field.style_mut();
        style.explanation_tooltips = false;
        style.drag_value_text_style = TextStyle::Button;
        style.visuals.widgets.inactive.weak_bg_fill = WHITE;
        let editor = field
            .add_enabled(
                enabled,
                DragValue::new(&mut self.turn_limit)
                    .range(1..=MAX_TURNS)
                    .speed(1.)
                    .custom_parser(|s| s.trim().parse::<u32>().ok().map(f64::from))
                    .update_while_editing(true),
            )
            .on_hover_text(&hint);
        self.turn_limit = self.turn_limit.clamp(1, MAX_TURNS);
        for (increase, label, dx) in [(false, "−", -33.5), (true, "+", 33.5)] {
            let on = enabled
                && if increase {
                    self.turn_limit < MAX_TURNS
                } else {
                    self.turn_limit > 1
                };
            let r = Rect::from_center_size(center + vec2(dx, 0.), vec2(26., 27.));
            let response = click(ui, ("step_turn", increase), r, on);
            let hot = on && (response.hovered() || response.has_focus());
            if hot {
                p.rect_filled(r, 6, SOFT);
            }
            middle(
                &p,
                r,
                label,
                strong(17.),
                if !on {
                    EDGE
                } else if hot {
                    BLUE
                } else {
                    BODY
                },
            );
            if on && response.clicked() {
                // A stale in-progress edit must not undo a step on focus loss.
                editor.surrender_focus();
                ui.data_mut(|d| d.remove::<String>(editor.id));
                if increase {
                    self.turn_limit += 1;
                } else {
                    self.turn_limit -= 1;
                }
            }
            response.on_hover_text(&hint);
        }
        if self.turn_limit != previous {
            self.save_turn_limit();
        }
    }

    fn window_picker(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        let free = self.run.is_none();
        let (x, y, w) = (r.left() + 20., r.top() + 31., r.width() - 40.);
        text(&p, x, y, "应用窗口", strong(17.), INK);
        let total = self.windows.len();
        panel(
            &p,
            rect(x + 79., y - 10., 30., 21.),
            7,
            rgb(232, 237, 245),
            Color32::TRANSPARENT,
        );
        middle(
            &p,
            rect(x + 79., y - 10., 30., 21.),
            &total.to_string(),
            strong(13.),
            BODY,
        );
        let btn = rect(x + w - 26., y - 15., 30., 30.);
        let resp = click(ui, "refresh", btn, free);
        if resp.hovered() {
            p.rect_filled(btn, 7, HOVER);
        }
        glyph(
            &p,
            btn.center(),
            "refresh",
            18.,
            if self.loading.is_some() { BLUE } else { BODY },
        );
        if (resp.clicked() || ui.input(|i| i.key_pressed(Key::F5)))
            && free
            && self.dialog == Dialog::None
        {
            self.refresh(ui.ctx());
        }
        resp.on_hover_text("刷新窗口列表  F5");
        edit(
            ui,
            "find_window",
            rect(x, y + 27., w, 38.),
            &mut self.filter,
            "搜索应用或窗口标题",
            Field::Search,
            free,
        );
        let rows = rect(
            r.left() + 11.,
            y + 79.,
            r.width() - 19.,
            r.bottom() - y - 131.,
        );
        let mut sub = child(ui, "window_grid", rows);
        let filter = self.filter.trim().to_lowercase();
        let mut next = None;
        let mut found = false;
        let mut active_shown = false;
        sub.spacing_mut().item_spacing = vec2(0., 4.);
        ScrollArea::vertical()
            .id_salt("windows_scroll")
            .auto_shrink([false, false])
            .show(&mut sub, |ui| {
                for win in &self.windows {
                    let name = friendly(&win.app);
                    if !filter.is_empty()
                        && !format!("{name} {} {}", win.app, win.title)
                            .to_lowercase()
                            .contains(&filter)
                    {
                        continue;
                    }
                    found = true;
                    let (rr, resp) = ui.allocate_exact_size(
                        vec2(ui.available_width() - 4., 64.),
                        if free && !win.minimized {
                            Sense::click()
                        } else {
                            Sense::hover()
                        },
                    );
                    let p = ui.painter();
                    let selected = self.active == Some(win.hwnd);
                    active_shown |= selected;
                    let hovered = resp.hovered() && free;
                    if selected {
                        panel(p, rr, 10, SOFT, rgb(205, 220, 255));
                    } else if hovered {
                        p.rect_filled(rr, 10, HOVER);
                    }
                    let ir = rect(rr.left() + 13., rr.center().y - 15., 30., 30.);
                    if let Some(i) = self.icons.get(&win.hwnd) {
                        p.image(
                            i.id(),
                            ir,
                            rect(0., 0., 1., 1.),
                            if win.minimized {
                                Color32::from_white_alpha(145)
                            } else {
                                WHITE
                            },
                        );
                    } else {
                        p.rect_filled(ir, 8, if selected { BLUE } else { rgb(222, 230, 244) });
                        glyph(
                            p,
                            ir.center(),
                            "window",
                            20.,
                            if selected { WHITE } else { QUIET },
                        );
                    }
                    let tx = rr.left() + 55.;
                    let end = rr.right() - 12.;
                    let bw = if win.minimized {
                        55.
                    } else if win.count > 1 {
                        53.
                    } else {
                        0.
                    };
                    clipped(
                        p,
                        rect(tx, rr.top() + 8., end - tx - bw - 3., 23.),
                        name,
                        strong(15.),
                        if selected {
                            BLUE
                        } else if win.minimized {
                            QUIET
                        } else {
                            INK
                        },
                    );
                    if bw > 0. {
                        let tag = if win.minimized {
                            "最小化".to_owned()
                        } else {
                            format!("{} 个窗口", win.count)
                        };
                        middle(
                            p,
                            rect(end - bw, rr.top() + 9., bw, 20.),
                            &tag,
                            font(12.),
                            if selected { BLUE } else { QUIET },
                        );
                    }
                    clipped(
                        p,
                        rect(tx, rr.top() + 32., end - tx, 22.),
                        &win.title,
                        font(13.),
                        if selected { rgb(76, 101, 157) } else { QUIET },
                    );
                    if resp.clicked() && free && !win.minimized {
                        next = Some(win.hwnd);
                    }
                    let tip = if win.minimized {
                        "请先还原窗口，再点刷新。".to_owned()
                    } else {
                        format!("{}\n{}.exe  ·  PID {}", win.title, win.app, win.pid)
                    };
                    resp.on_hover_cursor(if win.minimized {
                        CursorIcon::NotAllowed
                    } else {
                        CursorIcon::PointingHand
                    })
                    .on_hover_text(tip);
                }
            });
        if let Some(hw) = next {
            self.active = Some(hw);
        } else if !active_shown && free {
            self.active = None;
        }
        if !found {
            middle(
                &p,
                rect(rows.left(), rows.top() + 30., rows.width(), 38.),
                if self.loading.is_some() {
                    "正在查找窗口…"
                } else if filter.is_empty() {
                    "请先打开应用，再刷新列表"
                } else {
                    "没有匹配的窗口"
                },
                font(14.),
                QUIET,
            );
        }
        hline(&p, x, r.bottom() - 48., w);
        glyph(&p, pos2(x + 8., r.bottom() - 24.), "window", 16., QUIET);
        text(
            &p,
            x + 25.,
            r.bottom() - 24.,
            "同名窗口按应用合并",
            font(13.),
            QUIET,
        );
    }
    pub fn workspace(&mut self, ui: &mut Ui, left: Rect, r: Rect) {
        self.window_picker(ui, left);
        let p = ui.painter().clone();
        let free = self.run.is_none();
        let gap = if r.width() < 600. { 22. } else { 32. };
        let x = r.left() + gap;
        let y = r.top() + 32.;
        let w = r.width() - gap * 2.;
        text(&p, x, y, "新任务", strong(22.), INK);
        if self.operate {
            if self.start_prompt.skip
                && button(
                    ui,
                    "restore_start_prompt",
                    rect(x + 78., y - 14., 102., 30.),
                    "恢复启动提示",
                    "",
                    "link",
                    free && self.dialog == Dialog::None,
                )
            {
                self.start_prompt.remember(false);
            }
            if self.start_prompt.unsaved {
                let left = x + if self.start_prompt.skip { 183. } else { 82. };
                text(&p, left, y, "仅本次生效", font(12.), ORANGE);
            }
        }
        let switches = rect(x + w - 236., y - 17., 236., 38.);
        panel(&p, switches, 10, rgb(240, 243, 248), LINE);
        for (i, (icon, name)) in [("eye", "画面分析"), ("mouse", "后台操作")]
            .iter()
            .enumerate()
        {
            let rr = rect(
                switches.left() + 3. + 115. * i as f32,
                switches.top() + 3.,
                115.,
                32.,
            );
            let resp = click(ui, ("mode", i), rr, free);
            let selected = self.operate == (i == 1);
            if selected {
                panel(&p, rr, 8, WHITE, EDGE);
            }
            let fg = if selected {
                if self.operate { ORANGE } else { BLUE }
            } else if resp.hovered() {
                INK
            } else {
                QUIET
            };
            glyph(&p, pos2(rr.left() + 19., rr.center().y), icon, 17., fg);
            text(&p, rr.left() + 34., rr.center().y, name, strong(14.), fg);
            if resp.clicked() && free {
                self.operate = i == 1;
            }
        }
        let subtitle = match self.target() {
            Some(v) => format!(
                "{}  ·  {}.exe  ·  {}",
                friendly(&v.app),
                v.app,
                if v.count > 1 {
                    format!("检测到 {} 个窗口，可能一同共享", v.count)
                } else {
                    "仅共享此应用".to_owned()
                }
            ),
            None => "从左侧选择需要共享的应用窗口".to_owned(),
        };
        glyph(&p, pos2(x + 9., y + 40.), "window", 18., QUIET);
        clipped(
            &p,
            rect(x + 25., y + 27., w - 26., 26.),
            &subtitle,
            font(14.),
            BODY,
        );
        let task_rect = rect(x, y + 66., w, (r.height() * 0.278).clamp(125., 226.));
        let id = ui.id().with("task_text");
        let focused = ui.ctx().memory(|m| m.has_focus(id));
        panel(&p, task_rect, 12, WHITE, if focused { BLUE } else { EDGE });
        let area = rect(
            x + 16.,
            task_rect.top() + 12.,
            w - 28.,
            task_rect.height() - 65.,
        );
        let mut sub = child(ui, "task_region", area);
        let hint = if self.operate {
            "想在这个应用中做什么？"
        } else {
            "想了解这个窗口里的什么内容？"
        };
        ScrollArea::vertical()
            .id_salt("task_scroller")
            .auto_shrink([false, false])
            .show(&mut sub, |ui| {
                ui.add(
                    TextEdit::multiline(&mut self.task)
                        .id(id)
                        .frame(Frame::NONE)
                        .font(font(16.))
                        .desired_width(f32::INFINITY)
                        .desired_rows(5)
                        .char_limit(2000)
                        .interactive(free)
                        .hint_text(RichText::new(hint).font(font(16.)).color(QUIET)),
                );
            });
        let hints = if self.operate {
            [
                (
                    "输入文字",
                    "在当前输入框里输入“你好，Freefall”，写完就停，不按回车。",
                ),
                ("查找内容", "在当前页面找到搜索框，将焦点放在搜索框中。"),
                ("向下滚动", "将当前页面向下滚动一屏，然后停下。"),
            ]
        } else {
            [
                ("概括画面", "请用中文概括当前画面的内容，列出最重要的信息。"),
                ("提取文字", "请按阅读顺序提取画面中可见的文字。"),
                (
                    "排查报错",
                    "请解释画面中的错误，说明可能原因和下一步怎么排查。",
                ),
            ]
        };
        let slot = if self.operate && w < 550. { 81. } else { 88. };
        for (i, (name, task)) in hints.iter().enumerate() {
            if button(
                ui,
                name,
                rect(
                    x + 13. + i as f32 * slot,
                    task_rect.bottom() - 41.,
                    slot - 7.,
                    29.,
                ),
                name,
                "",
                "soft",
                free,
            ) {
                self.task = task.to_string();
                ui.ctx().memory_mut(|m| m.request_focus(id));
            }
        }
        if self.operate {
            self.turn_picker(
                ui,
                pos2(task_rect.right() - 160., task_rect.bottom() - 26.5),
            );
        }
        p.text(
            pos2(x + w - 15., task_rect.bottom() - 26.),
            Align2::RIGHT_CENTER,
            format!("{} / 2000", self.task.chars().count()),
            font(12.5),
            QUIET,
        );
        let by = task_rect.bottom() + 15.;
        let has_target = self.target().is_some();
        let ready = has_target && !self.task.trim().is_empty() && free && self.loading.is_none();
        let main = rect(x + w - 139., by, 139., 43.);
        let notice_width = if self.operate { w - 316. } else { w - 177. };
        let tip = if self.operate {
            "实际操作应用，连按两次 Esc 停止"
        } else {
            "仅分析画面，不点击或输入"
        };
        glyph(
            &p,
            pos2(x + 9., by + 11.),
            "shield",
            18.,
            if self.operate { ORANGE } else { QUIET },
        );
        clipped(
            &p,
            rect(x + 24., by - 1., notice_width, 24.),
            tip,
            font(13.5),
            if self.operate { ORANGE } else { BODY },
        );
        clipped(
            &p,
            rect(x + 24., by + 20., notice_width, 23.),
            &format!("任务和应用画面将发送给 {}", self.model.name()),
            font(12.5),
            QUIET,
        );
        if self.operate {
            let area = rect(main.left() - 140., main.center().y - 16., 131., 34.);
            let mut options = child(ui, "task_permissions", area);
            options.spacing_mut().icon_width = 17.;
            options.spacing_mut().icon_spacing = 6.;
            let check = &mut options.visuals_mut().widgets.inactive;
            check.bg_stroke = Stroke::new(1., if self.auto_approve { ORANGE } else { QUIET });
            check.bg_fill = if self.auto_approve { ORANGE } else { WHITE };
            check.weak_bg_fill = check.bg_fill;
            check.fg_stroke.color = WHITE;
            let label = if self.auto_approve {
                RichText::new("自动同意全部")
                    .font(strong(14.))
                    .color(ORANGE)
            } else {
                RichText::new("自动同意全部").font(font(14.)).color(BODY)
            };
            options
                .add_enabled(free, Checkbox::new(&mut self.auto_approve, label))
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(
                    "所有后台任务将自动同意二次确认，包括发送、删除和付款。\n取消勾选或退出程序后恢复逐步确认。强制禁止的操作仍会被拦截。",
                );
        }
        if let Some((_, run)) = &mut self.run {
            if button(
                ui,
                "stop",
                main,
                if run.stopping.is_some() {
                    "正在停止"
                } else {
                    "停止任务"
                },
                "stop",
                "danger",
                run.stopping.is_none(),
            ) {
                run.stop();
            }
        } else if button(
            ui,
            "start",
            main,
            if self.operate {
                "后台操作"
            } else {
                "开始分析"
            },
            "play",
            "main",
            ready,
        ) {
            if self.operate {
                if self.start_prompt.skip {
                    self.begin(ui.ctx(), Act::Operate);
                } else {
                    self.start_prompt.draft = false;
                    self.dialog = Dialog::Confirm;
                }
            } else {
                self.begin(ui.ctx(), Act::Analyze);
            }
        }
        let sy = by + 65.;
        hline(&p, x, sy, w);
        text(&p, x, sy + 30., "运行结果", strong(17.), INK);
        if !self.report.msg.is_empty() {
            let elapsed = self
                .run
                .as_ref()
                .map(|(_, r)| format!("  ·  {:.0} 秒", r.since.elapsed().as_secs_f32()))
                .unwrap_or_default();
            clipped(
                &p,
                rect(x + 87., sy + 17., w - 218., 26.),
                &format!("{}{}", self.report.caption, elapsed),
                font(13.),
                QUIET,
            );
            if free {
                if button(
                    ui,
                    "copy",
                    rect(x + w - 125., sy + 15., 86., 30.),
                    if self.copy_at.is_some() {
                        "已复制"
                    } else {
                        "复制"
                    },
                    "copy",
                    "link",
                    true,
                ) {
                    ui.ctx().copy_text(self.report.msg.clone());
                    self.copy_at = Some(Instant::now());
                    ui.ctx().request_repaint_after(Duration::from_millis(1600));
                }
                let rr = rect(x + w - 30., sy + 16., 30., 30.);
                let close = click(ui, "clear_result", rr, true);
                glyph(&p, rr.center(), "close", 15., QUIET);
                if close.clicked() {
                    self.report = Report::default();
                }
                close.on_hover_text("清空结果");
            }
        }
        let result = rect(x, sy + 56., w, r.bottom() - sy - 76.);
        if self.report.msg.is_empty() {
            let mid = result.center();
            if result.height() >= 100. {
                let offset = mid - vec2(0., 19.);
                p.circle_filled(offset, 35., rgb(243, 247, 255));
                let doc = Rect::from_center_size(offset - vec2(3., 0.), vec2(37., 43.));
                panel(
                    &p,
                    doc.translate(vec2(5., 4.)),
                    6,
                    rgb(213, 225, 253),
                    Color32::TRANSPARENT,
                );
                panel(&p, doc, 6, WHITE, rgb(149, 176, 242));
                for i in 0..3 {
                    p.line_segment(
                        [
                            doc.min + vec2(8., 13. + 7. * i as f32),
                            doc.min + vec2(if i == 2 { 20. } else { 28. }, 13. + 7. * i as f32),
                        ],
                        Stroke::new(2., rgb(156, 182, 242)),
                    );
                }
                p.circle_filled(doc.right_top() + vec2(-1., 4.), 11., rgb(231, 239, 255));
                glyph(&p, doc.right_top() + vec2(0., 3.), "spark", 18., BLUE);
            }
            middle(
                &p,
                Rect::from_center_size(
                    mid + vec2(0., if result.height() >= 100. { 34. } else { 0. }),
                    vec2(w, 28.),
                ),
                if self.operate {
                    "任务完成后，在这里查看操作结果"
                } else {
                    "分析结果将显示在这里"
                },
                font(14.),
                QUIET,
            );
        } else {
            let mut sub = child(ui, "answer", result);
            ScrollArea::vertical()
                .id_salt("result_scroll")
                .auto_shrink([false, false])
                .show(&mut sub, |ui| {
                    if !free {
                        ui.spinner();
                    }
                    ui.add(
                        Label::new(RichText::new(&self.report.msg).font(font(15.5)).color(
                            if self.report.state == "error" {
                                RED
                            } else {
                                INK
                            },
                        ))
                        .selectable(true)
                        .wrap(),
                    );
                });
        }
    }
}
