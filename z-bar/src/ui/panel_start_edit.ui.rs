//! One app or folder of Start: its name, icon, tag and place.
use super::icons;
use super::kit::{Act, Ui};
use super::model::{Model, Typing};
use super::panel_start::{badge, folder_face, folder_name, shade};
use crate::core::start::{folder_id, Folder, Tag, COLORS};
use smooth_shapes::{rect, Rect};
use winz_shared::t;

const LINE: f32 = 40.0;

pub fn paint(ui: &mut Ui, m: &Model, key: &str, inner: Rect) {
    let look = ui.look;
    let folder = folder_id(key).and_then(|id| m.start.folder(id));
    let inner = rect(inner.x, inner.y + 2.0, inner.w, inner.h - 2.0);
    let back = rect(inner.x, inner.y, 40.0, 40.0);
    ui.card(back);
    ui.glyph(icons::BACK, back, 19.0, look.text);
    ui.hit(back, 12.0, Act::Back);
    let spot = rect(back.right() + 12.0, inner.y, 40.0, 40.0);
    let name = match folder {
        Some(folder) => {
            folder_face(ui, m, folder, spot);
            folder_name(folder)
        }
        None => {
            if let Some(icon) = m.icons.get(key) {
                ui.p.image_fit(&icon, spot.inset(2.0, 2.0), 1.0);
            }
            m.entry(key).map_or("", |entry| entry.name.as_str())
        }
    };
    let words = rect(
        spot.right() + 12.0,
        inner.y,
        inner.right() - spot.right() - 100.0,
        40.0,
    );
    ui.text(name, words, 18.0, 600, look.text);
    if let Some(tag) = m.start.tag(key) {
        badge(ui, inner.right(), inner.y + 11.0, tag);
    }
    let mut y = inner.y + 68.0;
    if let Some(folder) = folder {
        y = looks(ui, m, folder, inner, y);
    } else {
        y = places(ui, m, key, inner, y);
    }
    y = tag(ui, m, key, inner, y);
    match folder {
        Some(folder) => contents(ui, m, folder, inner, y),
        None => folders(ui, m, key, inner, y),
    }
}

fn title(ui: &Ui, inner: Rect, y: f32, words: &str) -> f32 {
    let at = rect(inner.x, y, inner.w, 18.0);
    ui.text(words, at, 13.0, 600, ui.look.dim);
    y + 24.0
}

/// Colours in a row; the chosen one has a ring.
fn colors(ui: &mut Ui, r: Rect, chosen: usize, act: impl Fn(usize) -> Act) {
    let look = ui.look;
    for color in 0..COLORS {
        let cell = rect(r.x + color as f32 * 30.0, r.cy() - 14.0, 28.0, 28.0);
        if color == chosen {
            ui.p.stroke(cell.inset(1.0, 1.0), 9.0, 2.0, look.text);
        }
        ui.p.fill(cell.inset(5.0, 5.0), 6.0, shade(look, color));
        ui.hit(cell, 9.0, act(color));
    }
}

/// Where the thing stands, and one step to either side.
fn steps(ui: &mut Ui, m: &Model, key: &str, r: Rect) {
    if !m.start.pinned(key) {
        return;
    }
    let cells = r.columns(2, 8.0);
    ui.button(cells[0], t("Dời lên trước"), Act::Shift(key.into(), -1));
    ui.button(cells[1], t("Dời ra sau"), Act::Shift(key.into(), 1));
}

fn places(ui: &mut Ui, m: &Model, key: &str, inner: Rect, y: f32) -> f32 {
    let row = rect(inner.x, y, inner.w, LINE).columns(3, 8.0);
    ui.button(row[0], t("Mở"), Act::Launch(key.into()));
    let on_start = m.start.pinned(key);
    let words = if on_start {
        t("Bỏ ghim khỏi Start")
    } else {
        t("Ghim vào Start")
    };
    ui.button(row[1], words, Act::PinStart(key.into()));
    let on_bar = m
        .apps
        .iter()
        .any(|app| app.pinned && app.key.eq_ignore_ascii_case(key));
    let words = if on_bar {
        t("Bỏ ghim khỏi thanh")
    } else {
        t("Ghim vào thanh")
    };
    ui.button(row[2], words, Act::PinBar(key.into()));
    if !on_start {
        return y + LINE + 16.0;
    }
    let below = rect(inner.x, y + LINE + 8.0, inner.w, LINE);
    steps(ui, m, key, below);
    below.bottom() + 16.0
}

fn looks(ui: &mut Ui, m: &Model, folder: &Folder, inner: Rect, y: f32) -> f32 {
    let look = ui.look;
    let y = title(ui, inner, y, t("Tên folder"));
    let field = rect(inner.x, y, inner.w, LINE);
    let on = m.typing == Typing::Name;
    ui.entry(field, &folder.name, t("Gõ tên folder"), on);
    ui.hit(field, 10.0, Act::Type(Typing::Name));
    let y = title(ui, inner, field.bottom() + 14.0, t("Icon"));
    let cell = 34.0;
    let across = icons::FOLDERS.len() + 1;
    let step = (inner.w - cell) / (across - 1) as f32;
    for i in 0..across {
        let r = rect(inner.x + i as f32 * step, y, cell, cell);
        let icon = match i {
            0 => "",
            n => icons::FOLDERS[n - 1].0,
        };
        if folder.icon == icon {
            ui.p.fill(r, 9.0, shade(look, folder.color).alpha(0.3));
            ui.p.stroke(r, 9.0, 1.5, look.accent);
        }
        let path = if i == 0 {
            icons::APPS
        } else {
            icons::FOLDERS[i - 1].1
        };
        ui.glyph(path, r, 20.0, look.text);
        ui.hit(r, 9.0, Act::FolderIcon(folder.id, icon));
    }
    let row = rect(inner.x, y + cell + 6.0, inner.w, 32.0);
    let id = folder.id;
    colors(ui, row, folder.color, |color| Act::FolderColor(id, color));
    row.bottom() + 12.0
}

fn tag(ui: &mut Ui, m: &Model, key: &str, inner: Rect, y: f32) -> f32 {
    let y = title(ui, inner, y, t("Tag badge"));
    let none = Tag::default();
    let tag = m.start.tag(key).unwrap_or(&none);
    let field = rect(inner.x, y, inner.w - 256.0, LINE);
    ui.entry(field, &tag.text, t("Gõ vài chữ"), m.typing == Typing::Tag);
    ui.hit(field, 10.0, Act::Type(Typing::Tag));
    let row = rect(field.right() + 14.0, y, 242.0, LINE);
    colors(ui, row, tag.color, |color| Act::TagColor(key.into(), color));
    field.bottom() + 14.0
}

/// Which folder an app lies in.
fn folders(ui: &mut Ui, m: &Model, key: &str, inner: Rect, y: f32) {
    let look = ui.look;
    let y = title(ui, inner, y, t("Xếp vào folder"));
    let home = m.start.home_of(key);
    let columns = rect(inner.x, y, inner.w, LINE).columns(3, 8.0);
    for i in 0..=m.start.folders.len() {
        let column = columns[i % 3];
        let r = rect(column.x, y + (i / 3) as f32 * (LINE + 8.0), column.w, LINE);
        if r.bottom() > inner.bottom() {
            break;
        }
        ui.card(r);
        let spot = rect(r.x + 8.0, r.y + 8.0, 24.0, 24.0);
        let words = rect(spot.right() + 9.0, r.y, r.w - 48.0, r.h);
        // The way to a new one comes first, so that it is always there.
        let Some(folder) = i.checked_sub(1).and_then(|i| m.start.folders.get(i)) else {
            ui.glyph(icons::FOLDER, spot, 19.0, look.accent);
            ui.text(t("Folder mới"), words, 13.0, 600, look.text);
            ui.hit(r, 12.0, Act::NewFolder(Some(key.into())));
            continue;
        };
        if home == Some(folder.id) {
            ui.p.stroke(r, 12.0, 2.0, look.accent);
        }
        folder_face(ui, m, folder, spot);
        ui.text(folder_name(folder), words, 13.0, 400, look.text);
        ui.hit(r, 12.0, Act::PutIn(key.into(), folder.id));
    }
}

fn contents(ui: &mut Ui, m: &Model, folder: &Folder, inner: Rect, y: f32) {
    let look = ui.look;
    let words = t("Trong folder, bấm để lấy ra");
    let y = title(ui, inner, y, words);
    let bottom = rect(inner.x, inner.bottom() - 8.0 - LINE, inner.w, LINE);
    if folder.apps.is_empty() {
        let at = rect(inner.x, y, inner.w, 20.0);
        ui.text(t("Folder này chưa có app nào."), at, 13.0, 400, look.dim);
    }
    let across = (inner.w / 46.0) as usize;
    for (i, app) in folder.apps.iter().enumerate() {
        let (x, line) = ((i % across) as f32 * 46.0, (i / across) as f32 * 46.0);
        let r = rect(inner.x + x, y + line, 40.0, 40.0);
        if r.bottom() > bottom.y - 4.0 {
            break;
        }
        ui.card(r);
        if let Some(icon) = m.icons.get(app) {
            ui.p.image_fit(&icon, r.inset(8.0, 8.0), 1.0);
        }
        ui.hit(r, 12.0, Act::TakeOut(app.clone()));
    }
    let key = crate::core::start::folder_key(folder.id);
    let cells = bottom.columns(3, 8.0);
    let two = rect(cells[0].x, bottom.y, cells[1].right() - cells[0].x, LINE);
    steps(ui, m, &key, two);
    ui.card(cells[2]);
    ui.center(t("Xoá folder"), cells[2], 13.0, 600, look.bad);
    ui.hit(cells[2], 12.0, Act::RemoveFolder(folder.id));
}
