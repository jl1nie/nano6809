//! How the window's own buttons and rows look.
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Response, RichText, Role, Sense, Stroke, StrokeKind, WidgetInfo};

const FACE: Color32 = Color32::from_rgb(0x34, 0x34, 0x38);
const FACE_OVER: Color32 = Color32::from_rgb(0x42, 0x42, 0x47);
const FACE_DOWN: Color32 = Color32::from_rgb(0x29, 0x29, 0x2c);
const EDGE: Color32 = Color32::from_rgb(0x4c, 0x4c, 0x52);
const EDGE_OFF: Color32 = Color32::from_rgb(0x33, 0x33, 0x37);
const INK: Color32 = Color32::from_rgb(0xec, 0xec, 0xf0);
const INK_OFF: Color32 = Color32::from_rgb(0x6c, 0x6c, 0x73);
const BACK: Color32 = Color32::from_rgb(0x1c, 0x1c, 0x1f);
const PANEL: Color32 = Color32::from_rgb(0x25, 0x25, 0x29);
const ACCENT: Color32 = crate::AMBER;
const HIGH: f32 = 32.0;

pub fn style(s: &mut egui::Style) {
    s.spacing.button_padding = vec2(12.0, 6.0);
    s.spacing.item_spacing = vec2(8.0, 8.0);
    s.spacing.interact_size.y = 28.0;
    s.spacing.window_margin = 16.into();
    for (_, f) in s.text_styles.iter_mut() {
        f.size = f.size.max(12.0) + 0.5;
    }
    let v = &mut s.visuals;
    v.panel_fill = BACK;
    v.window_fill = BACK;
    v.window_stroke = Stroke::new(1.0, EDGE);
    v.window_corner_radius = 12.into();
    v.selection.bg_fill = Color32::from_rgb(0x5c, 0x42, 0x08);
    v.selection.stroke.color = crate::BRIGHT;
    let w = &mut v.widgets;
    for (x, face, edge) in [(&mut w.inactive, FACE, EDGE), (&mut w.hovered, FACE_OVER, INK_OFF), (&mut w.active, FACE_DOWN, INK_OFF), (&mut w.open, FACE_OVER, EDGE)] {
        x.weak_bg_fill = face;
        x.bg_fill = face;
        x.bg_stroke = Stroke::new(1.0, edge);
        x.fg_stroke.color = INK;
        x.corner_radius = 7.into();
        x.expansion = 0.0;
    }
    w.noninteractive.bg_stroke.color = EDGE_OFF;
    w.noninteractive.fg_stroke.color = Color32::from_rgb(0xc4, 0xc4, 0xca);
}

fn face(r: &Response, on: bool) -> (Color32, Color32) {
    match () {
        _ if !on => (Color32::TRANSPARENT, EDGE_OFF),
        _ if r.is_pointer_button_down_on() => (FACE_DOWN, EDGE),
        _ if r.hovered() => (FACE_OVER, INK_OFF),
        _ => (FACE, EDGE),
    }
}

fn sense(on: bool) -> Sense {
    if on { Sense::click() } else { Sense::hover() }
}

#[derive(Clone, Copy)]
pub enum Icon {
    Play,
    Again,
    Stop,
}

fn icon(p: &egui::Painter, c: egui::Pos2, i: Icon, ink: Color32) {
    match i {
        Icon::Play => {
            let at = vec![c + vec2(-4.0, -6.0), c + vec2(6.5, 0.0), c + vec2(-4.0, 6.0)];
            p.add(egui::Shape::convex_polygon(at, ink, Stroke::new(1.0, ink)));
        }
        Icon::Stop => _ = p.rect_filled(Rect::from_center_size(c, vec2(10.5, 10.5)), 2.0, ink),
        Icon::Again => {
            // most of a circle, and the arrow at its end
            let at = |a: f32, r: f32| c + egui::Vec2::angled(a) * r;
            let (from, to) = (0.1, 5.0);
            let line = (0..=24).map(|n| at(from + (to - from) * n as f32 / 24.0, 5.6)).collect();
            p.add(egui::Shape::line(line, Stroke::new(1.8, ink)));
            let ahead = egui::Vec2::angled(to + std::f32::consts::FRAC_PI_2) * 5.5;
            p.add(egui::Shape::convex_polygon(vec![at(to, 5.6) + ahead, at(to, 9.2), at(to, 2.0)], ink, Stroke::NONE));
        }
    }
}

/// A button of the bar. first: the one to press now.
pub fn tool(ui: &mut egui::Ui, i: Icon, name: &str, on: bool, first: bool) -> Response {
    let text = ui.painter().layout_no_wrap(name.into(), FontId::proportional(14.0), Color32::PLACEHOLDER);
    let (at, r) = ui.allocate_exact_size(vec2(text.size().x + 48.0, HIGH), sense(on));
    r.widget_info(|| WidgetInfo::labeled(Role::Button, on, name));
    let (mut fill, mut edge) = face(&r, on);
    let mut ink = if on { INK } else { INK_OFF };
    if on && first {
        fill = if r.is_pointer_button_down_on() { Color32::from_rgb(0xd8, 0x92, 0x00) } else if r.hovered() { Color32::from_rgb(0xff, 0xc2, 0x3d) } else { ACCENT };
        (edge, ink) = (fill, Color32::from_rgb(0x20, 0x16, 0x00));
    }
    let p = ui.painter();
    p.rect(at, 8.0, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
    icon(p, pos2(at.left() + 20.0, at.center().y), i, ink);
    p.galley(pos2(at.left() + 34.0, at.center().y - text.size().y / 2.0), text, ink);
    r
}

/// A button with a cog, drawn as no font here has one.
pub fn cog(ui: &mut egui::Ui, on: bool) -> Response {
    let (at, r) = ui.allocate_exact_size(vec2(38.0, HIGH), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, "Settings"));
    let (fill, edge) = face(&r, true);
    let p = ui.painter();
    p.rect(at, 8.0, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
    let (c, ink) = (at.center(), if on { ACCENT } else { INK });
    for i in 0..8 {
        let d = egui::Vec2::angled(i as f32 * std::f32::consts::TAU / 8.0);
        p.line_segment([c + d * 5.0, c + d * 8.2], Stroke::new(3.0, ink));
    }
    p.circle_stroke(c, 4.8, Stroke::new(2.4, ink));
    r
}

/// A quiet button at the end of a row.
pub fn small(ui: &mut egui::Ui, name: &str, on: bool) -> Response {
    let text = ui.painter().layout_no_wrap(name.into(), FontId::proportional(13.0), Color32::PLACEHOLDER);
    let (at, r) = ui.allocate_exact_size(vec2(text.size().x + 16.0, 26.0), sense(on));
    r.widget_info(|| WidgetInfo::labeled(Role::Button, on, name));
    if on && r.hovered() {
        ui.painter().rect_filled(at, 6.0, FACE_OVER);
    }
    ui.painter().galley(at.center() - text.size() / 2.0, text, if on { INK } else { INK_OFF });
    r
}

/// One of several, with a dot when it is the one, and small buttons at its end.
pub fn row(ui: &mut egui::Ui, name: &str, about: &str, chosen: bool, on: bool, end: impl FnOnce(&mut egui::Ui)) -> Response {
    let (at, r) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), sense(on));
    r.widget_info(|| WidgetInfo::selected(Role::RadioButton, on, chosen, name));
    let p = ui.painter().with_clip_rect(at.intersect(ui.clip_rect()));
    let fill = if on && r.hovered() { FACE_OVER } else if chosen { FACE } else { Color32::TRANSPARENT };
    p.rect(at, 8.0, fill, Stroke::new(1.0, if chosen { ACCENT } else { EDGE_OFF }), StrokeKind::Inside);
    let dot = pos2(at.left() + 20.0, at.center().y);
    p.circle_stroke(dot, 6.5, Stroke::new(1.5, if chosen { ACCENT } else if on { INK_OFF } else { EDGE_OFF }));
    if chosen {
        p.circle_filled(dot, 3.5, ACCENT);
    }
    let x = at.left() + 38.0;
    p.text(pos2(x, at.center().y - 8.5), Align2::LEFT_CENTER, name, FontId::proportional(14.0), if on { INK } else { INK_OFF });
    p.text(pos2(x, at.center().y + 9.5), Align2::LEFT_CENTER, about, FontId::proportional(12.0), INK_OFF.gamma_multiply(1.4));
    let inside = egui::UiBuilder::new().max_rect(at.shrink2(vec2(8.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center));
    end(&mut ui.new_child(inside)); // it is over the row: the next one's place stays
    r
}

/// A file or a folder of a list, over the whole width.
pub fn entry(ui: &mut egui::Ui, name: &str, size: &str, date: &str, folder: bool, chosen: bool) -> Response {
    let (at, r) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen, name));
    let p = ui.painter().with_clip_rect(at.intersect(ui.clip_rect()));
    if chosen || r.hovered() {
        p.rect_filled(at, 6.0, if r.hovered() { FACE_OVER } else { FACE });
    }
    let y = at.center().y;
    let left = at.left() + 8.0;
    if folder {
        // its tab, and the folder
        p.rect_filled(Rect::from_min_size(pos2(left, y - 6.5), vec2(7.0, 4.0)), 1.0, ACCENT);
        p.rect_filled(Rect::from_min_size(pos2(left, y - 4.5), vec2(15.0, 11.0)), 1.5, ACCENT);
    } else {
        p.rect_stroke(Rect::from_min_size(pos2(left + 2.0, y - 7.0), vec2(11.0, 14.0)), 1.5, Stroke::new(1.2, INK_OFF), StrokeKind::Inside);
    }
    p.text(pos2(left + 26.0, y), Align2::LEFT_CENTER, name, FontId::monospace(13.5), INK);
    let quiet = INK_OFF.gamma_multiply(1.4);
    p.text(pos2(at.right() - 160.0, y), Align2::RIGHT_CENTER, size, FontId::proportional(13.0), quiet);
    p.text(pos2(at.right() - 12.0, y), Align2::RIGHT_CENTER, date, FontId::proportional(13.0), quiet);
    r
}

/// Buttons in one piece, of which one is down: (name, possible, down).
/// The one pressed.
pub fn segments(ui: &mut egui::Ui, all: &[(&str, bool, bool)]) -> Option<usize> {
    let wide = 136.0;
    let (at, whole) = ui.allocate_exact_size(vec2(wide * all.len() as f32, HIGH), Sense::hover());
    ui.painter().rect(at, 8.0, FACE_DOWN, Stroke::new(1.0, EDGE), StrokeKind::Inside);
    let mut pressed = None;
    for (n, (name, on, down)) in all.iter().enumerate() {
        let part = Rect::from_min_size(at.min + vec2(wide * n as f32, 0.0), vec2(wide, HIGH)).shrink(3.0);
        let r = ui.interact(part, whole.id.with(n), sense(*on));
        r.widget_info(|| WidgetInfo::selected(Role::RadioButton, *on, *down, *name));
        if *down {
            ui.painter().rect_filled(part, 6.0, ACCENT);
        } else if *on && r.hovered() {
            ui.painter().rect_filled(part, 6.0, FACE_OVER);
        }
        let ink = if *down { Color32::from_rgb(0x20, 0x16, 0x00) } else if *on { INK } else { INK_OFF };
        ui.painter().text(part.center(), Align2::CENTER_CENTER, *name, FontId::proportional(14.0), ink);
        if r.clicked() {
            pressed = Some(n);
        }
    }
    pressed
}

/// A part of the settings.
pub fn section(ui: &mut egui::Ui, title: &str, inside: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(4.0);
    heading(ui, title);
    panel(ui, inside);
}

/// The same with a button at the end of its title.
pub fn section_with(ui: &mut egui::Ui, title: &str, end: impl FnOnce(&mut egui::Ui), inside: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        heading(ui, title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), end);
    });
    panel(ui, inside);
}

fn heading(ui: &mut egui::Ui, title: &str) {
    ui.label(RichText::new(title).size(12.5).color(INK_OFF.gamma_multiply(1.5)));
}

fn panel(ui: &mut egui::Ui, inside: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new().fill(PANEL).corner_radius(10).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        inside(ui);
    });
}
