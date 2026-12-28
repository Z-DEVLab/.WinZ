use super::icons;
use super::kit::{Act, Panel, Ui};
use super::model::{Model, StartView};
use crate::core::apps::Entry;
use crate::core::look::Look;
use crate::core::start::{folder_id, folder_key, Drop, Folder, Tag, COLORS};
use crate::core::text::rank;
use crate::platform::power::Power;
use smooth_shapes::color::{rgb, Color};
use smooth_shapes::{rect, Rect};
use winz_shared::{t, tf};

pub const WIDTH: f32 = 560.0;
pub const HEIGHT: f32 = 620.0;
const PAD: f32 = 16.0;
const FOOT: f32 = 54.0;
const ROW: f32 = 40.0;
const TILE: f32 = 86.0;
const COLUMNS: usize = 5;
const HEAD: f32 = PAD + 44.0 + 14.0;

/// What the list shows for a query, the best answer first.
pub fn found<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let mut out: Vec<(u8, &Entry)> = entries
        .iter()
        .filter_map(|entry| rank(&entry.name, query).map(|place| (place, entry)))
        .collect();
    if !query.trim().is_empty() {
        out.sort_by_key(|(place, _)| *place);
    }
    out.into_iter().map(|(_, entry)| entry).collect()
}

pub fn paint(ui: &mut Ui, m: &Model, w: f32, h: f32) {
    let inner = rect(PAD, PAD, w - 2.0 * PAD, h - PAD - FOOT);
    ui.header(w, HEAD);
    match &m.view {
        StartView::Home => home(ui, m, inner),
        StartView::Folder(id) => match m.start.folder(*id) {
            Some(folder) => inside(ui, m, folder, inner),
            None => home(ui, m, inner),
        },
        StartView::Fill(id) => match m.start.folder(*id) {
            Some(folder) => fill(ui, m, folder, inner),
            None => home(ui, m, inner),
        },
        StartView::Edit(key) => super::panel_start_edit::paint(ui, m, key, inner),
    }
    foot(ui, m, rect(0.0, h - FOOT, w, FOOT));
}

/// A word that does something, at the right end of a line. Returns where it begins.
fn link(ui: &mut Ui, right: f32, y: f32, words: &str, act: Act) -> f32 {
    let look = ui.look;
    let wide = ui.width(words, 12.0, 600) + 18.0;
    let r = rect(right - wide, y - 4.0, wide, 26.0);
    ui.raised(r, 8.0);
    ui.center(words, r, 12.0, 600, look.text);
    ui.hit(r, 8.0, act);
    r.x - 8.0
}

/// The search in the header of the page.
fn search(ui: &mut Ui, m: &Model, inner: Rect, hint: &str, left: f32) {
    let look = ui.look;
    let field = rect(inner.x + left, inner.y, inner.w - left, 44.0);
    ui.field(field, &m.query, hint, true);
    let esc = rect(inner.right() - 46.0, inner.y + 11.0, 36.0, 22.0);
    ui.p.fill(esc, 6.0, look.fill);
    ui.center("Esc", esc, 12.0, 400, look.dim);
}

/// What lies between the header and the footer.
fn below(inner: Rect) -> Rect {
    let y = HEAD + 8.0;
    rect(inner.x, y, inner.w, inner.bottom() - 6.0 - y)
}

/// Everything on this page scrolls together, so no pinned thing is ever out of reach.
fn home(ui: &mut Ui, m: &Model, inner: Rect) {
    let look = ui.look;
    search(ui, m, inner, t("Tìm app, công cụ"), 0.0);
    m.tiles.borrow_mut().clear();
    let view = below(inner);
    let searching = !m.query.trim().is_empty();
    let hidden = m.start.hide_all_apps && !searching;
    let pins: Vec<&str> = m
        .start
        .pins()
        .iter()
        .map(String::as_str)
        .filter(|key| known(m, key))
        .collect();
    let list = found(&m.entries, &m.query);
    let above = if searching {
        0.0
    } else {
        34.0 + tiles_high(pins.len()) + 18.0
    };
    let below = if hidden {
        0.0
    } else {
        32.0 + list.len().div_ceil(2).max(1) as f32 * ROW
    };
    let shift = m.scroll_by(above + below - view.h);
    let before = ui.hits.len();
    ui.p.clip(view);
    let y = view.y - shift;
    if !searching {
        let head = rect(inner.x, y + 6.0, 200.0, 18.0);
        ui.text(t("Đã ghim"), head, 13.0, 600, look.text);
        let words = if hidden {
            t("Hiện tất cả app")
        } else {
            t("Ẩn tất cả app")
        };
        let left = link(ui, inner.right(), head.y, words, Act::AllApps);
        link(ui, left, head.y, t("Folder mới"), Act::NewFolder(None));
        let area = rect(inner.x, y + 34.0, inner.w, tiles_high(pins.len()));
        *m.tiles.borrow_mut() = tiles(ui, m, &pins, area, view);
    }
    if !hidden {
        let y = y + above;
        let title = if searching {
            t("Kết quả")
        } else {
            t("Tất cả app")
        };
        ui.text(
            title,
            rect(inner.x, y + 4.0, 200.0, 18.0),
            13.0,
            600,
            look.text,
        );
        let hint = rect(inner.x + 90.0, y + 4.0, inner.w - 90.0, 18.0);
        let words = t("Kéo app lên trên để ghim hoặc thả vào folder");
        ui.right(words, hint, 12.0, 400, look.faint);
        let area = rect(inner.x, y + 32.0, inner.w, 0.0);
        rows(ui, m, &list, area, view, None);
    }
    ui.p.unclip();
    ui.cut_hits(before, view.y);
    carried(ui, m);
}

/// All apps with a mark at those that lie in the folder.
fn fill(ui: &mut Ui, m: &Model, folder: &Folder, inner: Rect) {
    let look = ui.look;
    back(ui, inner);
    let hint = tf("Thêm app vào {}", &[&folder_name(folder)]);
    search(ui, m, inner, &hint, 54.0);
    let view = below(inner);
    let list = found(&m.entries, &m.query);
    let shift = m.scroll_by(32.0 + list.len().div_ceil(2) as f32 * ROW - view.h);
    let before = ui.hits.len();
    ui.p.clip(view);
    let y = view.y - shift;
    let head = rect(inner.x, y + 4.0, inner.w, 18.0);
    ui.text(t("Bấm để thêm hoặc lấy ra"), head, 13.0, 600, look.text);
    let count = tf("{} app trong folder", &[&folder.apps.len()]);
    ui.right(&count, head, 12.0, 400, look.accent);
    let area = rect(inner.x, y + 32.0, inner.w, 0.0);
    rows(ui, m, &list, area, view, Some(folder.id));
    ui.p.unclip();
    ui.cut_hits(before, view.y);
}

fn back(ui: &mut Ui, inner: Rect) {
    let r = rect(inner.x, inner.y + 2.0, 40.0, 40.0);
    ui.card(r);
    ui.glyph(icons::BACK, r, 19.0, ui.look.text);
    ui.hit(r, 12.0, Act::Back);
}

/// What hangs on the pointer, above everything else.
fn carried(ui: &mut Ui, m: &Model) {
    let Some(carry) = &m.carry else { return };
    let look = ui.look;
    let r = rect(carry.at.0 - 24.0, carry.at.1 - 24.0, 48.0, 48.0);
    ui.p.fill(r, 13.0, look.tint.alpha(0.92));
    ui.p.stroke(r, 13.0, 1.5, look.accent);
    face(ui, m, &carry.key, r.inset(8.0, 8.0));
}

fn face(ui: &mut Ui, m: &Model, key: &str, r: Rect) {
    match folder_id(key).and_then(|id| m.start.folder(id)) {
        Some(folder) => folder_face(ui, m, folder, r.inset(-2.0, -2.0)),
        None => {
            if let Some(icon) = m.icons.get(key) {
                ui.p.image_fit(&icon, r, 1.0);
            }
        }
    }
}

fn known(m: &Model, key: &str) -> bool {
    match folder_id(key) {
        Some(id) => m.start.folder(id).is_some(),
        None => m.entry(key).is_some(),
    }
}

/// The apps of one folder.
fn inside(ui: &mut Ui, m: &Model, folder: &Folder, inner: Rect) {
    let look = ui.look;
    back(ui, inner);
    let spot = rect(inner.x + 52.0, inner.y + 2.0, 40.0, 40.0);
    folder_face(ui, m, folder, spot);
    let edit = rect(inner.right() - 90.0, inner.y + 4.0, 90.0, 36.0);
    ui.button(edit, t("Chỉnh sửa"), Act::Edit(folder_key(folder.id)));
    let add = rect(edit.x - 8.0 - 116.0, edit.y, 116.0, 36.0);
    more(ui, add, folder.id);
    let words = rect(
        spot.right() + 12.0,
        inner.y,
        add.x - spot.right() - 20.0,
        44.0,
    );
    ui.text(folder_name(folder), words, 18.0, 600, look.text);
    let view = below(inner);
    let apps: Vec<&str> = folder
        .apps
        .iter()
        .map(String::as_str)
        .filter(|key| known(m, key))
        .collect();
    if apps.is_empty() {
        let words = t("Folder này chưa có app nào.");
        let at = rect(view.x, view.y + view.h * 0.32, view.w, 24.0);
        ui.center(words, at, 14.0, 400, look.dim);
        let add = rect(view.cx() - 80.0, at.bottom() + 12.0, 160.0, 42.0);
        more(ui, add, folder.id);
        return;
    }
    let shift = m.scroll_by(tiles_high(apps.len()) + 6.0 - view.h);
    let before = ui.hits.len();
    ui.p.clip(view);
    let area = rect(view.x, view.y + 6.0 - shift, view.w, 0.0);
    tiles(ui, m, &apps, area, view);
    ui.p.unclip();
    ui.cut_hits(before, view.y);
}

/// The way to fill a folder, always in the same colour.
fn more(ui: &mut Ui, r: Rect, id: u32) {
    let look = ui.look;
    ui.p.fill(r, 12.0, look.accent);
    let wide = ui.width(t("Thêm app"), 13.0, 600) + 24.0;
    let left = r.cx() - wide / 2.0;
    let sign = rect(left, r.y, 18.0, r.h);
    ui.p.glyph(icons::PLUS, sign, 16.0, 2.2, look.on_accent);
    let words = rect(left + 24.0, r.y, wide, r.h);
    ui.text(t("Thêm app"), words, 13.0, 600, look.on_accent);
    ui.hit(r, 12.0, Act::Fill(id));
}

/// What a folder without a name is called.
pub fn folder_name(folder: &Folder) -> &str {
    match folder.name.trim() {
        "" => t("Folder mới"),
        name => name,
    }
}

/// The icon of a folder: the one the user chose, or the first apps inside.
pub fn folder_face(ui: &mut Ui, m: &Model, folder: &Folder, r: Rect) {
    let look = ui.look;
    let color = shade(look, folder.color);
    let round = r.w * 0.28;
    ui.p.fill(r, round, color.alpha(0.28));
    ui.p.stroke(r, round, 1.0, color.alpha(0.6));
    if let Some((_, path)) = icons::FOLDERS.iter().find(|(key, _)| *key == folder.icon) {
        ui.p.glyph(path, r, r.w * 0.6, 1.9, look.text);
        return;
    }
    if folder.apps.is_empty() {
        ui.p.glyph(icons::FOLDER, r, r.w * 0.6, 1.9, look.text);
        return;
    }
    let cell = r.w * 0.34;
    let gap = r.w * 0.08;
    let left = r.cx() - cell - gap / 2.0;
    let top = r.cy() - cell - gap / 2.0;
    for (i, app) in folder.apps.iter().take(4).enumerate() {
        if let Some(icon) = m.icons.get(app) {
            let x = left + (i % 2) as f32 * (cell + gap);
            let y = top + (i / 2) as f32 * (cell + gap);
            ui.p.image_fit(&icon, rect(x, y, cell, cell), 1.0);
        }
    }
}

/// The colours of tags and folders. The first one follows the theme.
pub fn shade(look: &Look, color: usize) -> Color {
    const SHADES: [u32; COLORS - 1] = [
        0x3b82f6, 0x06b6d4, 0x22c55e, 0xfacc15, 0xfb923c, 0xef4444, 0xd946ef,
    ];
    match color {
        0 => look.accent,
        n => rgb(SHADES[(n - 1).min(SHADES.len() - 1)]),
    }
}

/// `right` and `top` are its corner. Returns how wide it is.
pub fn badge(ui: &Ui, right: f32, top: f32, tag: &Tag) -> f32 {
    let words = tag.text.trim();
    if words.is_empty() {
        return 0.0;
    }
    let back = shade(ui.look, tag.color);
    let dark = rgb(0x101418);
    let ink = if dark.contrast(back) > Color::WHITE.contrast(back) {
        dark
    } else {
        Color::WHITE
    };
    let wide = ui.width(words, 11.0, 600) + 12.0;
    let r = rect(right - wide, top, wide, 17.0);
    ui.p.fill(r, 6.0, back);
    ui.center(words, r, 11.0, 600, ink);
    wide
}

fn tiles_high(count: usize) -> f32 {
    match count.div_ceil(COLUMNS) {
        0 => 24.0,
        lines => lines as f32 * (TILE + 8.0) - 8.0,
    }
}

/// `area` moves with the page, `view` is what can be seen of it. Returns where the tiles are.
fn tiles(ui: &mut Ui, m: &Model, keys: &[&str], area: Rect, view: Rect) -> Vec<(String, Rect)> {
    let look = ui.look;
    if keys.is_empty() {
        let r = rect(area.x, area.y, area.w, 24.0);
        ui.text(t("Chưa ghim app nào."), r, 13.0, 400, look.dim);
        return Vec::new();
    }
    let to = m.carry.as_ref().and_then(|carry| carry.to.as_ref());
    let columns = area.columns(COLUMNS, 8.0);
    let mut out = Vec::new();
    for (i, key) in keys.iter().enumerate() {
        let column = columns[i % COLUMNS];
        let y = area.y + (i / COLUMNS) as f32 * (TILE + 8.0);
        let r = rect(column.x, y, column.w, TILE);
        out.push((key.to_string(), r));
        if r.bottom() < view.y || r.y > view.bottom() {
            continue;
        }
        ui.card(r);
        if to == Some(&Drop::Onto(key.to_string())) {
            ui.p.fill(r, 12.0, look.accent.alpha(0.24));
            ui.p.stroke(r, 12.0, 2.0, look.accent);
        }
        let spot = rect(r.cx() - 18.0, r.y + 12.0, 36.0, 36.0);
        face(ui, m, key, spot);
        let (name, act) = match folder_id(key).and_then(|id| m.start.folder(id)) {
            Some(folder) => (folder_name(folder), Act::OpenFolder(folder.id)),
            None => {
                let name = m.entry(key).map_or("", |entry| entry.name.as_str());
                (name, Act::Launch(key.to_string()))
            }
        };
        let words = rect(r.x + 6.0, r.y + 56.0, r.w - 12.0, 20.0);
        ui.center(name, words, 13.0, 600, look.text);
        if let Some(tag) = m.start.tag(key) {
            badge(ui, r.right() - 6.0, r.y + 6.0, tag);
        }
        let seen = cut(r, view);
        if seen.h > 8.0 {
            ui.hit(seen, 12.0, act).alt = Some(Act::Edit(key.to_string()));
        }
    }
    if let Some(Drop::At(at)) = to {
        let line = match out.get(*at) {
            Some((_, r)) => rect(r.x - 5.5, r.y + 6.0, 3.0, r.h - 12.0),
            None => {
                let r = out[out.len() - 1].1;
                rect(r.right() + 2.5, r.y + 6.0, 3.0, r.h - 12.0)
            }
        };
        ui.p.fill(line, 1.5, look.accent);
    }
    out
}

/// With `folder` a click puts an app in or takes it out, otherwise it starts the app.
fn rows(ui: &mut Ui, m: &Model, list: &[&Entry], area: Rect, view: Rect, folder: Option<u32>) {
    let look = ui.look;
    let searching = !m.query.trim().is_empty();
    if list.is_empty() {
        let words = if m.entries.is_empty() {
            t("Đang đọc danh sách app…").to_string()
        } else {
            tf("Không có app nào tên “{}”.", &[&m.query.trim()])
        };
        let at = rect(area.x, area.y, area.w, 24.0);
        ui.text(&words, at, 13.0, 400, look.dim);
        return;
    }
    let columns = area.columns(2, 10.0);
    for (i, entry) in list.iter().enumerate() {
        let column = columns[i % 2];
        let y = area.y + (i / 2) as f32 * ROW;
        let r = rect(column.x, y, column.w, ROW - 2.0);
        if r.bottom() < view.y || r.y > view.bottom() {
            continue;
        }
        if searching && i == 0 {
            ui.p.fill(r, 10.0, look.accent.alpha(0.2));
        }
        if let Some(icon) = m.icons.get(&entry.id) {
            let spot = rect(r.x + 8.0, r.y + 7.0, 24.0, 24.0);
            ui.p.image_fit(&icon, spot, 1.0);
        }
        let end = rect(r.right() - 34.0, r.cy() - 15.0, 30.0, 30.0);
        let tag = m.start.tag(&entry.id);
        let taken = tag.map_or(0.0, |tag| badge(ui, end.x - 4.0, r.cy() - 8.5, tag) + 6.0);
        let words = rect(r.x + 43.0, r.y, end.x - r.x - 47.0 - taken, r.h);
        ui.text(&entry.name, words, 13.0, 400, look.text);
        let seen = cut(r, view);
        let home = m.start.home_of(&entry.id);
        if let Some(id) = folder {
            let inside = home == Some(id);
            let mark = end.center(22.0, 22.0);
            if inside {
                ui.p.fill(mark, 7.0, look.accent);
                ui.p.glyph(icons::CHECK, mark, 15.0, 2.4, look.on_accent);
            } else {
                ui.well(mark, 7.0);
                ui.p.glyph(icons::PLUS, mark, 13.0, 2.0, look.dim);
            }
            ui.hit(seen, 10.0, Act::PutIn(entry.id.clone(), id));
            continue;
        }
        ui.hit(seen, 10.0, Act::Launch(entry.id.clone())).alt = Some(Act::Edit(entry.id.clone()));
        let pinned = home.is_some() || m.start.pinned(&entry.id);
        if pinned {
            ui.p.fill(end.inset(2.0, 2.0), 8.0, look.accent.alpha(0.2));
        }
        let color = if pinned { look.accent } else { look.faint };
        ui.glyph(icons::PIN, end, 16.0, color);
        let seen = cut(end, view);
        if seen.h > 8.0 {
            ui.hit(seen, 8.0, Act::PinStart(entry.id.clone()));
        }
    }
}

/// The part of a row that is inside its list.
pub fn cut(r: Rect, view: Rect) -> Rect {
    let y = r.y.max(view.y);
    rect(r.x, y, r.w, (r.bottom().min(view.bottom()) - y).max(0.0))
}

fn foot(ui: &mut Ui, m: &Model, r: Rect) {
    let look = ui.look;
    ui.footer(r);
    ui.p.circle(r.x + 32.0, r.cy(), 16.0, look.accent);
    ui.p.circle(r.x + 32.0, r.cy(), 15.0, look.tint.mix(look.accent, 0.28));
    ui.center("Z", rect(r.x + 16.0, r.y, 32.0, r.h), 14.0, 600, look.text);
    let words = rect(r.x + 60.0, r.cy() - 17.0, r.w - 240.0, 17.0);
    ui.text("WinZ Start", words, 13.0, 600, look.text);
    let armed = match &m.armed {
        Some(Act::Power(Power::Off)) => Some(t("Bấm lần nữa để tắt máy")),
        Some(Act::Power(Power::Restart)) => Some(t("Bấm lần nữa để khởi động lại")),
        Some(Act::Power(Power::Sleep)) => Some(t("Bấm lần nữa để ngủ")),
        _ => None,
    };
    let (line, color) = match (armed, &m.notice) {
        (Some(line), _) => (line, look.bad),
        (None, Some(notice)) => (notice.as_str(), look.warn),
        (None, None) if m.try_mode => (t("Đang chạy thử, Taskbar vẫn còn"), look.dim),
        (None, None) => (t("Bấm phím Win để mở"), look.dim),
    };
    ui.text(line, words.offset(0.0, 17.0), 12.0, 400, color);
    let buttons = [
        (icons::GEAR, Act::Open(Panel::Settings)),
        (icons::LOCK, Act::Power(Power::Lock)),
        (icons::MOON, Act::Power(Power::Sleep)),
        (icons::RESTART, Act::Power(Power::Restart)),
        (icons::POWER, Act::Power(Power::Off)),
    ];
    for (i, (icon, act)) in buttons.into_iter().rev().enumerate() {
        let b = rect(
            r.right() - 14.0 - 36.0 - i as f32 * 40.0,
            r.cy() - 18.0,
            36.0,
            36.0,
        );
        let on = m.is_armed(&act);
        if on {
            ui.p.fill(b, 10.0, look.bad.alpha(0.2));
        }
        ui.glyph(icon, b, 19.0, if on { look.bad } else { look.text });
        ui.hit(b, 10.0, act);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_start_with_the_query_come_first() {
        let entry = |name: &str| Entry {
            id: name.to_string(),
            name: name.to_string(),
            target: None,
        };
        let all = [
            entry("Nhạc"),
            entry("Notepad"),
            entry("Windows Notes"),
            entry("Paint"),
        ];
        let names: Vec<_> = found(&all, "not").iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Notepad", "Windows Notes"]);
        assert_eq!(found(&all, "").len(), 4);
        assert_eq!(found(&all, "nhac").len(), 1);
    }
}
