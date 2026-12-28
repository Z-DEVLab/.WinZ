//! Small things several parts of the window are made of.
use super::icons;
use super::model::{Act, Model, Typing, Ui};
use crate::core::item::{Item, Kind};
use crate::core::place::Place;
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};

pub fn icon_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Folder => icons::FOLDER,
        Kind::Image => icons::IMAGE,
        Kind::Video => icons::FILM,
        Kind::Audio => icons::MUSIC,
        Kind::Document | Kind::Text | Kind::Other => icons::DOC,
        Kind::Code => icons::CODE,
        Kind::Archive => icons::ZIP,
        Kind::Program => icons::APPS,
    }
}

/// A folder has a little of the accent in it, so it stands out between files.
pub fn draw_icon(ui: &Ui, item: &Item, r: Rect, size: f32, opacity: f32) {
    let kind = item.kind();
    let width = if size > 60.0 { 1.0 } else { 1.7 };
    if kind == Kind::Folder {
        let k = size / 24.0;
        let at = r.center(size, size);
        let body = rect(at.x + 3.5 * k, at.y + 7.5 * k, 17.0 * k, 11.5 * k);
        ui.p.fill(body, 1.5 * k, ui.look.accent.alpha(0.30 * opacity));
        ui.p.glyph(icons::FOLDER, r, size, width, ui.look.accent.alpha(opacity));
    } else {
        ui.p.glyph(icon_of(kind), r, size, width, ui.look.dim.alpha(opacity));
    }
}

/// A place that can be opened, with a menu of its own on the right button.
pub fn place_hit(ui: &mut Ui, r: Rect, radius: f32, place: Place) {
    let menu = Act::PlaceMenu(place.clone());
    ui.hit(r, radius, Act::Go(place)).alt = Some(menu);
}

/// A square button with nothing but an icon.
pub fn tool(ui: &mut Ui, r: Rect, icon: &'static str, act: Act, able: bool) {
    let color = if able {
        ui.look.text
    } else {
        ui.look.faint.alpha(0.5)
    };
    ui.glyph(icon, r, 19.0, color);
    if able {
        ui.hit(r, 10.0, act);
    }
}

pub fn action(ui: &mut Ui, r: Rect, label: &str, act: Act) {
    ui.p.fill(r, 12.0, ui.look.accent);
    ui.center(label, r, 14.0, 600, ui.look.on_accent);
    ui.hit(r, 12.0, act);
}

/// The text that is being typed, with what is marked and the caret.
pub fn typed(ui: &mut Ui, m: &Model, typing: &Typing, words: Rect, size: f32) {
    let text = typing.field.text();
    let before = ui.p.measure(&typing.field.before_caret(), size, 400);
    let over = (before - words.w + 6.0).max(0.0);
    let x = words.x - over;
    m.text_at.set(x);
    ui.p.clip(words);
    if let Some((lead, marked)) = typing.field.marked() {
        let from = ui.p.measure(&lead, size, 400);
        let wide = ui.p.measure(&marked, size, 400);
        let r = rect(x + from, words.cy() - size * 0.8, wide, size * 1.6);
        ui.p.fill(r, 4.0, ui.look.accent.alpha(0.38));
    }
    let long = rect(x, words.y, words.w + over + 4000.0, words.h);
    ui.text(&text, long, size, 400, ui.look.text);
    ui.p.unclip();
    *ui.caret = Some(rect(x + before, words.cy() - size * 0.68, 1.5, size * 1.36));
}

/// Used and free space of a drive.
pub fn meter(ui: &Ui, r: Rect, part: f32) {
    let color = if part >= 0.9 {
        ui.look.bad
    } else {
        ui.look.accent
    };
    ui.p.fill(r, r.h / 2.0, ui.look.line);
    let full = rect(r.x, r.y, (r.w * part.clamp(0.0, 1.0)).max(r.h), r.h);
    ui.p.fill(full, r.h / 2.0, color);
}

pub fn dimmed(color: Color, on: bool) -> Color {
    if on {
        color.alpha(color.a * 0.5)
    } else {
        color
    }
}
