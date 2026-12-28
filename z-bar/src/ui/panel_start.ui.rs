use super::icons;
use super::kit::{Act, Panel, Ui};
use super::model::{Model, StartView};
use crate::core::apps::Entry;
use crate::core::look::Look;
use crate::core::start::{folder_id, folder_key, Folder, Tag, COLORS};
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
const COLUMNS: usize = 4;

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
    match &m.view {
        StartView::Home => home(ui, m, inner),
        StartView::Folder(id) => match m.start.folder(*id) {
            Some(folder) => inside(ui, m, folder, inner),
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
    ui.p.fill(r, 8.0, look.fill);
    ui.center(words, r, 12.0, 600, look.text);
    ui.hit(r, 8.0, act);
    r.x - 8.0
}

fn home(ui: &mut Ui, m: &Model, inner: Rect) {
    let look = ui.look;
    let field = rect(inner.x, inner.y, inner.w, 44.0);
    ui.field(field, &m.query, t("Tìm app, công cụ"), true);
    let esc = rect(inner.right() - 46.0, inner.y + 11.0, 36.0, 22.0);
    ui.p.fill(esc, 6.0, look.fill);
    ui.center("Esc", esc, 12.0, 400, look.dim);

    let mut y = inner.y + 44.0 + 14.0;
    let searching = !m.query.trim().is_empty();
    let hidden = m.start.hide_all_apps;
    let bottom = inner.bottom() - 8.0;
    if !searching {
        let head = rect(inner.x, y, 200.0, 18.0);
        ui.text(t("Đã ghim"), head, 13.0, 600, look.dim);
        let words = if hidden {
            t("Hiện tất cả app")
        } else {
            t("Ẩn tất cả app")
        };
        let left = link(ui, inner.right(), y, words, Act::AllApps);
        link(ui, left, y, t("Folder mới"), Act::NewFolder(None));
        y += 28.0;
        let pins: Vec<&str> = m
            .start
            .pins()
            .iter()
            .map(String::as_str)
            .filter(|key| known(m, key))
            .collect();
        if hidden {
            let view = rect(inner.x, y, inner.w, bottom - y);
            tiles(ui, m, &pins, view, true);
            return;
        }
        let shown = &pins[..pins.len().min(2 * COLUMNS)];
        let rows = shown.len().div_ceil(COLUMNS).max(1) as f32;
        let high = if pins.is_empty() {
            24.0
        } else {
            rows * (TILE + 8.0) - 8.0
        };
        tiles(ui, m, shown, rect(inner.x, y, inner.w, high), false);
        y += high + 14.0;
    }
    let list = found(&m.entries, &m.query);
    let title = if searching {
        t("Kết quả")
    } else {
        t("Tất cả app")
    };
    ui.text(title, rect(inner.x, y, 200.0, 18.0), 13.0, 600, look.dim);
    let hint = rect(inner.x + 90.0, y, inner.w - 90.0, 18.0);
    let words = t("Chuột phải để ghim, gắn tag, xếp folder");
    ui.right(words, hint, 12.0, 400, look.faint);
    y += 26.0;

    let view = rect(inner.x, y, inner.w, bottom - y);
    if list.is_empty() {
        let words = if m.entries.is_empty() {
            t("Đang đọc danh sách app…").to_string()
        } else {
            tf("Không có app nào tên “{}”.", &[&m.query.trim()])
        };
        let at = rect(view.x, view.y, view.w, 24.0);
        ui.text(&words, at, 13.0, 400, look.dim);
    } else {
        rows(ui, m, &list, view, searching);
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
    let back = rect(inner.x, inner.y, 40.0, 40.0);
    ui.card(back);
    ui.glyph(icons::BACK, back, 19.0, look.text);
    ui.hit(back, 12.0, Act::Back);
    let spot = rect(back.right() + 12.0, inner.y, 40.0, 40.0);
    folder_face(ui, m, folder, spot);
    let words = rect(spot.right() + 12.0, inner.y, 280.0, 40.0);
    ui.text(folder_name(folder), words, 18.0, 600, look.text);
    let edit = rect(inner.right() - 90.0, inner.y + 2.0, 90.0, 36.0);
    ui.button(edit, t("Chỉnh sửa"), Act::Edit(folder_key(folder.id)));
    let y = inner.y + 56.0;
    let view = rect(inner.x, y, inner.w, inner.bottom() - 8.0 - y);
    let apps: Vec<&str> = folder
        .apps
        .iter()
        .map(String::as_str)
        .filter(|key| known(m, key))
        .collect();
    if apps.is_empty() {
        let at = rect(view.x, view.y, view.w, 24.0);
        let words = t("Folder trống. Chuột phải vào một app rồi chọn folder này.");
        ui.text(words, at, 13.0, 400, look.dim);
        return;
    }
    tiles(ui, m, &apps, view, true);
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

fn tiles(ui: &mut Ui, m: &Model, keys: &[&str], view: Rect, scrolls: bool) {
    let look = ui.look;
    if keys.is_empty() {
        let r = rect(view.x, view.y, view.w, 24.0);
        ui.text(t("Chưa ghim app nào."), r, 13.0, 400, look.dim);
        return;
    }
    let lines = keys.len().div_ceil(COLUMNS) as f32;
    let shift = if scrolls {
        m.scroll_by(lines * (TILE + 8.0) - 8.0 - view.h)
    } else {
        0.0
    };
    let columns = view.columns(COLUMNS, 8.0);
    ui.p.clip(view);
    for (i, key) in keys.iter().enumerate() {
        let column = columns[i % COLUMNS];
        let y = view.y + (i / COLUMNS) as f32 * (TILE + 8.0) - shift;
        let r = rect(column.x, y, column.w, TILE);
        if r.bottom() < view.y || r.y > view.bottom() {
            continue;
        }
        ui.card(r);
        let spot = rect(r.cx() - 18.0, r.y + 12.0, 36.0, 36.0);
        let folder = folder_id(key).and_then(|id| m.start.folder(id));
        let (name, act) = match folder {
            Some(folder) => {
                folder_face(ui, m, folder, spot.inset(-2.0, -2.0));
                (folder_name(folder), Act::OpenFolder(folder.id))
            }
            None => {
                if let Some(icon) = m.icons.get(key) {
                    ui.p.image_fit(&icon, spot, 1.0);
                }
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
    ui.p.unclip();
}

fn rows(ui: &mut Ui, m: &Model, list: &[&Entry], view: Rect, searching: bool) {
    let look = ui.look;
    let lines = list.len().div_ceil(2);
    let shift = m.scroll_by(lines as f32 * ROW - view.h);
    let columns = view.columns(2, 10.0);
    ui.p.clip(view);
    for (i, entry) in list.iter().enumerate() {
        let column = columns[i % 2];
        let y = view.y + (i / 2) as f32 * ROW - shift;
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
        let tag = m.start.tag(&entry.id);
        let taken = tag.map_or(0.0, |tag| badge(ui, r.right() - 8.0, r.cy() - 8.5, tag));
        let words = rect(r.x + 43.0, r.y, r.w - 53.0 - taken, r.h);
        ui.text(&entry.name, words, 13.0, 400, look.text);
        let seen = cut(r, view);
        ui.hit(seen, 10.0, Act::Launch(entry.id.clone())).alt = Some(Act::Edit(entry.id.clone()));
    }
    ui.p.unclip();
}

/// The part of a row that is inside its list.
pub fn cut(r: Rect, view: Rect) -> Rect {
    let y = r.y.max(view.y);
    rect(r.x, y, r.w, (r.bottom().min(view.bottom()) - y).max(0.0))
}

fn foot(ui: &mut Ui, m: &Model, r: Rect) {
    let look = ui.look;
    ui.p.fill(r, 0.0, look.fill);
    ui.line(rect(r.x, r.y, r.w, 1.0));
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
