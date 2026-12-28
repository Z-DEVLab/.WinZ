//! The files, as rows or as tiles. Only what can be seen is painted.
use super::bits::{action, dimmed, draw_icon, typed};
use super::icons;
use super::model::{Act, Deed, Model, Ui, What};
use crate::core::geometry::View;
use crate::core::item::{Item, SortKey};
use crate::core::place::{name_of, Place};
use crate::core::tab::State;
use crate::core::words::{count, size, when};
use crate::platform::folders::local;
use smooth_shapes::{rect, Rect};
use winz_shared::{t, tf};

struct Columns {
    name: Rect,
    date: Option<Rect>,
    kind: Option<Rect>,
    size: Rect,
}

fn columns(r: Rect, wide_kind: bool) -> Columns {
    let inner = rect(r.x + 14.0, r.y, r.w - 28.0, r.h);
    let mut right = inner.right();
    let mut take = |w: f32| {
        let cell = rect(right - w, inner.y, w, inner.h);
        right -= w + 14.0;
        cell
    };
    let size = take(82.0);
    let kind = (inner.w > 600.0).then(|| take(if wide_kind { 190.0 } else { 118.0 }));
    let date = (inner.w > 430.0).then(|| take(128.0));
    Columns {
        name: rect(inner.x, inner.y, right - inner.x, inner.h),
        date,
        kind,
        size,
    }
}

pub fn date(m: &Model, item: &Item) -> String {
    local(item.modified).map_or_else(String::new, |at| when(at, m.now))
}

pub fn size_of(m: &Model, item: &Item) -> String {
    if !item.is_folder {
        return size(item.size);
    }
    match m.counts.get(&item.path()) {
        Some(n) => tf("{} mục", &[&count(n)]),
        None => String::new(),
    }
}

/// Where it lies matters more than its type while searching and in the bin.
fn shows_folder(m: &Model) -> bool {
    m.here().is_search() || m.here().place == Place::Bin
}

pub fn paint(ui: &mut Ui, m: &Model, w: f32, h: f32) {
    let tab = m.here();
    match &tab.state {
        State::Failed(why) => return note(ui, w, h, why, Some((t("Thử lại"), Deed::Refresh))),
        // Most folders are there before anybody could read this.
        State::Loading if tab.len() == 0 => return,
        _ => {}
    }
    if tab.view == View::List {
        header(ui, m, w);
    }
    if tab.len() == 0 {
        let words = if tab.searching {
            t("Đang tìm…")
        } else if tab.is_search() {
            t("Không có file nào khớp. Thử từ khác hoặc xoá ô tìm kiếm.")
        } else if tab.place == Place::Bin {
            t("Thùng rác đang trống.")
        } else {
            t("Thư mục này đang trống. Kéo file vào đây hoặc nhấn chuột phải để tạo mới.")
        };
        note(ui, w, h, words, None);
    } else {
        let top = m.rows.top();
        ui.p.clip(rect(0.0, top, w, h - top));
        for i in m.rows.seen(tab.scroll) {
            let Some(item) = tab.item(i) else { continue };
            let r = m.rows.place(i, tab.scroll);
            back(ui, m, i, r);
            match tab.view {
                View::List => row(ui, m, item, r),
                View::Grid => tile(ui, m, item, r),
            }
            let seen = rect(r.x, r.y.max(top), r.w, r.bottom().min(h) - r.y.max(top));
            if seen.h > 0.0 {
                ui.hit(seen, radius(tab.view), Act::Item(i));
            }
        }
        if let Some(band) = m.band {
            let r = band.offset(0.0, -tab.scroll);
            ui.p.fill(r, 6.0, ui.look.accent.alpha(0.16));
            ui.p.stroke(r, 6.0, 1.0, ui.look.accent.alpha(0.7));
        }
        ui.p.unclip();
        bar(ui, m, w, h);
    }
    if m.drop_here {
        let r = rect(6.0, 6.0, w - 12.0, h - 12.0);
        ui.p.stroke(r, 14.0, 2.0, ui.look.accent);
    }
}

fn radius(view: View) -> f32 {
    match view {
        View::List => 11.0,
        View::Grid => 14.0,
    }
}

fn back(ui: &Ui, m: &Model, i: usize, r: Rect) {
    let tab = m.here();
    let radius = radius(tab.view);
    if m.drop_on == Some(i) {
        ui.p.fill(r, radius, ui.look.accent.alpha(0.4));
    } else if tab.picks.has(i) {
        ui.p.fill(r, radius, ui.look.accent.alpha(0.24));
        ui.p.stroke(r, radius, 1.0, ui.look.accent.alpha(0.6));
    }
}

fn note(ui: &mut Ui, w: f32, h: f32, words: &str, button: Option<(&str, Deed)>) {
    let y = (h * 0.42).max(60.0);
    ui.center(words, rect(20.0, y, w - 40.0, 24.0), 14.0, 400, ui.look.dim);
    if let Some((label, deed)) = button {
        let r = rect(w / 2.0 - 70.0, y + 38.0, 140.0, 42.0);
        action(ui, r, label, Act::Do(deed));
    }
}

fn header(ui: &mut Ui, m: &Model, w: f32) {
    let tab = m.here();
    let r = rect(14.0, 8.0, w - 28.0, 32.0);
    let c = columns(r, shows_folder(m));
    let bin = tab.place == Place::Bin;
    let date = if bin {
        t("Ngày xoá")
    } else {
        t("Sửa lần cuối")
    };
    let kind = match (bin, shows_folder(m)) {
        (true, _) => t("Vị trí cũ"),
        (_, true) => t("Nằm trong"),
        _ => t("Loại"),
    };
    let cells = [
        (Some(c.name), t("Tên"), SortKey::Name),
        (c.date, date, SortKey::Modified),
        (c.kind, kind, SortKey::Type),
        (Some(c.size), t("Kích thước"), SortKey::Size),
    ];
    for (cell, label, key) in cells {
        let Some(cell) = cell else { continue };
        let on = tab.sort.key == key;
        let color = if on { ui.look.text } else { ui.look.dim };
        let long = ui.width(label, 13.0, 600);
        if key == SortKey::Size {
            ui.right(label, cell, 13.0, 600, color);
        } else {
            ui.text(label, cell, 13.0, 600, color);
        }
        if on {
            let x = if key == SortKey::Size {
                cell.right() - long - 17.0
            } else {
                cell.x + long + 5.0
            };
            let icon = if tab.sort.down {
                icons::DOWN
            } else {
                icons::UP
            };
            ui.p.glyph(
                icon,
                rect(x, cell.y, 12.0, cell.h),
                11.0,
                2.4,
                ui.look.accent,
            );
        }
        if key != SortKey::Type || !shows_folder(m) {
            let r = rect(cell.x - 8.0, cell.y + 2.0, cell.w + 14.0, cell.h - 4.0);
            ui.hit(r, 8.0, Act::Sort(key));
        }
    }
}

fn row(ui: &mut Ui, m: &Model, item: &Item, r: Rect) {
    let c = columns(r, shows_folder(m));
    let faded = item.hidden || m.is_cut(item);
    let icon = rect(c.name.x, r.y, 24.0, r.h);
    match m.picture(item, 24.0) {
        Some(image) => ui.p.image_fit(
            &image,
            icon.center(24.0, 24.0),
            if faded { 0.5 } else { 1.0 },
        ),
        None => draw_icon(ui, item, icon, 23.0, if faded { 0.5 } else { 1.0 }),
    }
    let words = rect(
        icon.right() + 13.0,
        r.y,
        c.name.right() - icon.right() - 13.0,
        r.h,
    );
    if !rename_box(ui, m, item, words.inset(-6.0, 5.0)) {
        let color = dimmed(ui.look.text, faded);
        ui.text(item.shown(m.settings.extensions), words, 14.0, 400, color);
    }
    let quiet = dimmed(ui.look.dim, faded);
    if let Some(cell) = c.date {
        ui.text(&date(m, item), cell, 13.0, 400, quiet);
    }
    if let Some(cell) = c.kind {
        let words = if shows_folder(m) {
            name_of(&item.folder)
        } else {
            item.type_name()
        };
        ui.text(&words, cell, 13.0, 400, quiet);
    }
    ui.right(&size_of(m, item), c.size, 13.0, 400, quiet);
}

fn tile(ui: &mut Ui, m: &Model, item: &Item, r: Rect) {
    let faded = if item.hidden || m.is_cut(item) {
        0.5
    } else {
        1.0
    };
    let spot = rect(r.x, r.y + 12.0, r.w, 86.0);
    match m.picture(item, 112.0) {
        Some(image) if item.kind() == crate::core::item::Kind::Program => {
            ui.p.image_fit(&image, spot.center(56.0, 56.0), faded);
        }
        Some(image) => ui.p.image(&image, spot.center(112.0, 78.0), 9.0, faded),
        None => draw_icon(ui, item, spot, 72.0, faded),
    }
    let words = rect(r.x + 8.0, r.y + 104.0, r.w - 16.0, 22.0);
    if !rename_box(ui, m, item, rect(r.x + 4.0, words.y - 5.0, r.w - 8.0, 32.0)) {
        let color = dimmed(ui.look.text, faded < 1.0);
        ui.center(item.shown(m.settings.extensions), words, 13.0, 400, color);
        let under = words.offset(0.0, 20.0);
        ui.center(
            &size_of(m, item),
            under,
            12.0,
            400,
            dimmed(ui.look.dim, faded < 1.0),
        );
    }
}

fn rename_box(ui: &mut Ui, m: &Model, item: &Item, r: Rect) -> bool {
    let Some(typing) = m.typing.as_ref() else {
        return false;
    };
    if !matches!(&typing.what, What::Rename(path) if *path == item.path()) {
        return false;
    }
    let wrong = typing.trouble.is_some();
    ui.p.fill(r, 9.0, ui.look.tint);
    let edge = if wrong { ui.look.bad } else { ui.look.accent };
    ui.p.stroke(r, 9.0, 1.5, edge);
    typed(ui, m, typing, r.inset(9.0, 0.0), 14.0);
    true
}

fn bar(ui: &Ui, m: &Model, w: f32, h: f32) {
    let room = m.rows.room();
    if room <= 0.0 {
        return;
    }
    let top = m.rows.top() + 4.0;
    let long = h - top - 6.0;
    let part = (h / (h + room)).clamp(0.06, 1.0);
    let y = top + (m.here().scroll / room).clamp(0.0, 1.0) * long * (1.0 - part);
    let r = rect(w - 8.0, y, 4.0, long * part);
    ui.p.fill(r, 2.0, ui.look.dim.alpha(0.45));
}
