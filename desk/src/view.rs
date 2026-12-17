use eframe::egui::*;
pub const INK: Color32 = rgb(25, 34, 53);
pub const BODY: Color32 = rgb(69, 82, 105);
pub const QUIET: Color32 = rgb(103, 118, 142);
pub const LINE: Color32 = rgb(225, 230, 239);
pub const EDGE: Color32 = rgb(207, 216, 229);
pub const SIDE: Color32 = rgb(247, 249, 252);
pub const WHITE: Color32 = Color32::WHITE;
pub const BLUE: Color32 = rgb(45, 90, 222);
pub const SOFT: Color32 = rgb(232, 239, 255);
pub const HOVER: Color32 = rgb(237, 241, 248);
pub const GREEN: Color32 = rgb(14, 134, 97);
pub const ORANGE: Color32 = rgb(177, 85, 22);
pub const RED: Color32 = rgb(192, 48, 58);
pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
pub fn icon_data() -> IconData {
    IconData {
        rgba: include_bytes!(concat!(env!("OUT_DIR"), "/icon.rgba")).to_vec(),
        width: 64,
        height: 64,
    }
}
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w.max(0.), h.max(0.)))
}
pub fn font(n: f32) -> FontId {
    FontId::proportional(n)
}
pub fn strong(n: f32) -> FontId {
    FontId::new(n, FontFamily::Name("head".into()))
}
pub fn setup(ctx: &Context) {
    ctx.set_theme(Theme::Light);
    let mut f = FontDefinitions::default();
    let base = std::path::PathBuf::from(
        std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()),
    )
    .join("Fonts");
    for (family, names) in [
        (
            FontFamily::Proportional,
            ["segoeui.ttf", "msyh.ttc", "Deng.ttf"],
        ),
        (
            FontFamily::Name("head".into()),
            ["seguisb.ttf", "msyhbd.ttc", "Dengb.ttf"],
        ),
    ] {
        let mut faces = Vec::new();
        for (i, n) in names.iter().enumerate() {
            if i == 2 && faces.iter().any(|s: &String| s.starts_with("msyh")) {
                break;
            }
            if let Ok(bytes) = std::fs::read(base.join(n)) {
                f.font_data
                    .insert(n.to_string(), FontData::from_owned(bytes).into());
                faces.push(n.to_string());
            }
        }
        faces.extend(f.families[&FontFamily::Proportional].clone());
        f.families.insert(family, faces);
    }
    ctx.set_fonts(f);
    ctx.global_style_mut(|s| {
        s.visuals = Visuals::light();
        s.visuals.panel_fill = WHITE;
        s.visuals.window_fill = WHITE;
        s.visuals.override_text_color = Some(INK);
        s.visuals.selection.bg_fill = rgb(191, 212, 255);
        s.visuals.selection.stroke = Stroke::new(1.5, BLUE);
        s.visuals.widgets.inactive.weak_bg_fill = SIDE;
        s.visuals.widgets.hovered.weak_bg_fill = SOFT;
        s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1., LINE);
        s.spacing.interact_size = vec2(36., 30.);
        s.spacing.item_spacing = vec2(6., 6.);
        s.text_styles.insert(TextStyle::Body, font(15.));
        s.text_styles.insert(TextStyle::Button, font(14.));
        s.text_styles.insert(TextStyle::Small, font(13.));
        s.animation_time = 0.12;
    });
}
pub fn panel(p: &Painter, r: Rect, rad: u8, bg: Color32, edge: Color32) {
    p.rect_filled(r, rad, bg);
    if edge != Color32::TRANSPARENT {
        p.rect_stroke(r, rad, Stroke::new(1., edge), StrokeKind::Inside);
    }
}
pub fn hline(p: &Painter, x: f32, y: f32, w: f32) {
    p.line_segment([pos2(x, y), pos2(x + w, y)], Stroke::new(1., LINE));
}
pub fn text(p: &Painter, x: f32, y: f32, t: &str, f: FontId, c: Color32) {
    p.text(pos2(x, y), Align2::LEFT_CENTER, t, f, c);
}
pub fn middle(p: &Painter, r: Rect, t: &str, f: FontId, c: Color32) {
    p.text(r.center(), Align2::CENTER_CENTER, t, f, c);
}
pub fn clipped(p: &Painter, r: Rect, t: &str, f: FontId, c: Color32) {
    if r.width() < 3. {
        return;
    }
    let mut job = text::LayoutJob::simple_singleline(t.to_string(), f, c);
    job.wrap = text::TextWrapping::truncate_at_width(r.width());
    let gal = p.layout_job(job);
    p.with_clip_rect(r)
        .galley(pos2(r.left(), r.center().y - gal.size().y / 2.), gal, c);
}
pub fn child(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, r: Rect) -> Ui {
    let mut u = ui.new_child(
        UiBuilder::new()
            .id_salt(id)
            .max_rect(r)
            .layout(Layout::top_down(Align::Min)),
    );
    u.set_clip_rect(r.intersect(ui.clip_rect()));
    u
}
pub fn click(ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug, r: Rect, on: bool) -> Response {
    let resp = ui.interact(
        r,
        ui.id().with(id),
        if on { Sense::click() } else { Sense::hover() },
    );
    if on {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}
// Vector glyphs in a 24-unit viewBox.
pub fn glyph(p: &Painter, at: Pos2, k: &str, size: f32, c: Color32) {
    let q = |x: f32, y: f32| at + vec2(x - 12., y - 12.) * (size / 24.);
    let line = Stroke::new((size / 12.).clamp(1.3, 2.5), c);
    let path = |ps: &[(f32, f32)]| {
        p.add(Shape::line(
            ps.iter().map(|&(x, y)| q(x, y)).collect(),
            line,
        ));
    };
    let dot = |x, y, r: f32| {
        p.circle_filled(q(x, y), r * size / 24., c);
    };
    let ring = |x, y, r: f32| {
        p.circle_stroke(q(x, y), r * size / 24., line);
    };
    let square = |x, y, u, v| {
        p.rect_stroke(
            Rect::from_two_pos(q(x, y), q(u, v)),
            2,
            line,
            StrokeKind::Middle,
        );
    };
    match k {
        "refresh" => {
            let a: Vec<_> = (0..=30)
                .map(|i| {
                    let t = 0.22 + i as f32 * 0.18;
                    (12. + 8.4 * t.cos(), 12. + 8.4 * t.sin())
                })
                .collect();
            path(&a);
            path(&[(19., 2.), (19., 7.), (14., 7.)]);
        }
        "search" => {
            ring(10., 10., 6.8);
            path(&[(15., 15.), (21., 21.)])
        }
        "check" => path(&[(3.5, 12.5), (9., 17.8), (20.5, 6.5)]),
        "close" => {
            path(&[(5., 5.), (19., 19.)]);
            path(&[(19., 5.), (5., 19.)])
        }
        "copy" => {
            square(8., 8., 21., 21.);
            path(&[(5., 16.), (3., 16.), (3., 3.), (16., 3.), (16., 5.)]);
        }
        "play" => {
            p.add(Shape::convex_polygon(
                vec![q(6., 3.), q(20., 12.), q(6., 21.)],
                c,
                Stroke::NONE,
            ));
        }
        "eye" => {
            path(&[
                (1., 12.),
                (4., 8.),
                (8., 5.),
                (12., 4.5),
                (16., 5.),
                (20., 8.),
                (23., 12.),
                (20., 16.),
                (16., 19.),
                (12., 19.5),
                (8., 19.),
                (4., 16.),
                (1., 12.),
            ]);
            ring(12., 12., 3.4);
        }
        "mouse" => path(&[
            (4., 3.),
            (20., 10.),
            (14., 12.),
            (20., 18.),
            (17., 21.),
            (11., 14.5),
            (9., 20.),
            (4., 3.),
        ]),
        "down" => path(&[(5., 9.), (12., 16.), (19., 9.)]),
        "stop" => {
            p.rect_filled(Rect::from_two_pos(q(5., 5.), q(19., 19.)), 2, c);
        }
        "window" => {
            square(2., 3., 22., 21.);
            path(&[(2., 9.), (22., 9.)]);
            dot(6., 6., 0.9);
            dot(9., 6., 0.9);
        }
        "shield" => {
            path(&[
                (12., 2.),
                (21., 5.),
                (20., 13.),
                (17., 18.),
                (12., 22.),
                (7., 18.),
                (4., 13.),
                (3., 5.),
                (12., 2.),
            ]);
            path(&[(8., 11.5), (11., 14.5), (16., 9.)]);
        }
        "settings" => {
            path(&[(2., 7.), (6., 7.)]);
            ring(9., 7., 2.8);
            path(&[(12., 7.), (22., 7.)]);
            path(&[(2., 17.), (12., 17.)]);
            ring(15., 17., 2.8);
            path(&[(18., 17.), (22., 17.)]);
        }
        "test" => {
            path(&[
                (1., 12.),
                (6., 12.),
                (10., 4.),
                (14., 20.),
                (18., 12.),
                (23., 12.),
            ]);
        }
        "spark" => {
            path(&[
                (10., 3.),
                (12.5, 10.),
                (19., 13.),
                (12.5, 15.),
                (10., 22.),
                (7.5, 15.),
                (1., 13.),
                (7.5, 10.),
                (10., 3.),
            ]);
            path(&[(19., 1.), (19., 7.)]);
            path(&[(16., 4.), (22., 4.)]);
        }
        "note" => {
            square(4., 2., 20., 22.);
            for y in [8., 12., 16.] {
                path(&[(8., y), (if y == 16. { 13. } else { 16. }, y)]);
            }
        }
        "lock" => {
            square(4., 10., 20., 21.);
            path(&[
                (7., 10.),
                (7., 6.),
                (9., 3.),
                (12., 2.),
                (15., 3.),
                (17., 6.),
                (17., 10.),
            ]);
            dot(12., 15., 1.45);
        }
        _ => {}
    }
}
pub fn button(ui: &Ui, id: &str, r: Rect, label: &str, icon: &str, kind: &str, on: bool) -> bool {
    let resp = click(ui, id, r, on);
    let h = resp.hovered() && on;
    let (bg, border, fg) = match kind {
        "main" => (
            if !on {
                rgb(164, 184, 234)
            } else if h {
                rgb(33, 73, 195)
            } else {
                BLUE
            },
            Color32::TRANSPARENT,
            WHITE,
        ),
        "danger" => (
            if h { rgb(167, 47, 55) } else { RED },
            Color32::TRANSPARENT,
            WHITE,
        ),
        "soft" => (
            if h { SOFT } else { SIDE },
            Color32::TRANSPARENT,
            if h { BLUE } else { BODY },
        ),
        "link" => (
            if h { SOFT } else { Color32::TRANSPARENT },
            Color32::TRANSPARENT,
            BLUE,
        ),
        _ => (
            if h { SIDE } else { WHITE },
            if h { BLUE } else { EDGE },
            if h { BLUE } else { BODY },
        ),
    };
    let p = ui.painter();
    panel(p, r, 8, bg, if resp.has_focus() { BLUE } else { border });
    let fg = if !on && kind != "main" {
        rgb(151, 162, 180)
    } else {
        fg
    };
    let font = if r.height() >= 38. {
        strong(15.)
    } else {
        font(13.5)
    };
    let t = p.layout_no_wrap(label.into(), font, fg);
    let pad = if icon.is_empty() { 0. } else { 23. };
    let x = r.center().x - (t.size().x + pad) * 0.5;
    if pad > 0. {
        glyph(p, pos2(x + 8., r.center().y), icon, 17., fg);
    }
    p.galley(pos2(x + pad, r.center().y - t.size().y / 2.), t, fg);
    on && resp.clicked()
}
pub enum Field {
    Secret,
    Search,
    Model,
}
pub fn edit(
    ui: &mut Ui,
    id: &str,
    r: Rect,
    val: &mut String,
    hint: &str,
    kind: Field,
    on: bool,
) -> Response {
    let password = matches!(kind, Field::Secret);
    let search = matches!(kind, Field::Search);
    let widget_id = ui.id().with(id);
    let focus = ui.ctx().memory(|m| m.has_focus(widget_id));
    let p = ui.painter();
    panel(
        p,
        r,
        8,
        if on { WHITE } else { SIDE },
        if focus { BLUE } else { EDGE },
    );
    let pad = if search {
        glyph(p, pos2(r.left() + 18., r.center().y), "search", 17., QUIET);
        35.
    } else {
        12.
    };
    let clear = !val.is_empty() && on;
    let mut cleared = false;
    if clear {
        let close = rect(r.right() - 30., r.center().y - 12., 24., 24.);
        let resp = click(ui, ("clear", id), close, true);
        glyph(
            p,
            close.center(),
            "close",
            14.,
            if resp.hovered() { INK } else { QUIET },
        );
        if resp.clicked() {
            val.clear();
            cleared = true;
        }
    }
    let box_r = rect(
        r.left() + pad,
        r.center().y - 12.,
        r.width() - pad - if clear { 30. } else { 10. },
        24.,
    );
    let mut sub = child(ui, id, box_r);
    let mut resp = sub.add_sized(
        box_r.size(),
        TextEdit::singleline(val)
            .id(widget_id)
            .password(password)
            .interactive(on)
            .font(font(14.5))
            .frame(Frame::NONE)
            .vertical_align(Align::Center)
            .char_limit(if password { 1024 } else { 256 })
            .hint_text(RichText::new(hint).color(QUIET).font(font(14.))),
    );
    if cleared {
        resp.mark_changed();
        resp.request_focus();
    }
    resp
}
