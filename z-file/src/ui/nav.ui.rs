//! The places at the left.
use super::bits::{meter, place_hit};
use super::icons;
use super::model::{Model, Ui};
use crate::core::place::{bin, drive_letter, home, name_of, same, Place};
use crate::core::words::size;
use smooth_shapes::rect;
use winz_shared::{t, tf};

struct Row {
    icon: &'static str,
    name: String,
    place: Place,
}

fn rows(m: &Model) -> Vec<Row> {
    let mut out = vec![Row {
        icon: icons::HOME,
        name: home().into(),
        place: Place::Home,
    }];
    let known = [
        (icons::DESKTOP, t("Màn hình chính"), &m.known.desktop),
        (icons::DOWNLOAD, t("Tải xuống"), &m.known.downloads),
        (icons::DOC, t("Tài liệu"), &m.known.documents),
        (icons::IMAGE, t("Ảnh"), &m.known.pictures),
        (icons::MUSIC, t("Nhạc"), &m.known.music),
        (icons::FILM, "Video", &m.known.videos),
    ];
    for (icon, name, path) in known {
        if let Some(path) = path {
            out.push(Row {
                icon,
                name: name.into(),
                place: Place::Folder(path.clone()),
            });
        }
    }
    for pin in &m.saved.pins {
        out.push(Row {
            icon: icons::FOLDER,
            name: name_of(pin),
            place: Place::Folder(pin.clone()),
        });
    }
    out.push(Row {
        icon: icons::TRASH,
        name: bin().into(),
        place: Place::Bin,
    });
    out
}

fn is_at(m: &Model, place: &Place) -> bool {
    match (&m.here().place, place) {
        (Place::Folder(a), Place::Folder(b)) => same(a, b),
        (a, b) => a == b,
    }
}

/// Returns how high all of it is.
pub fn paint(ui: &mut Ui, m: &Model, w: f32, scroll: f32) -> f32 {
    // The whole column, however far it is scrolled.
    ui.p.fill(rect(0.0, 0.0, w, 1e4), 0.0, ui.look.well);
    let mut y = 12.0 - scroll;
    let title = |ui: &Ui, words: &str, y: f32| {
        let r = rect(22.0, y, w - 30.0, 26.0);
        ui.text(words, r, 13.0, 600, ui.look.dim);
    };
    title(ui, t("Ghim nhanh"), y);
    y += 30.0;
    let mut lit = false;
    for row in rows(m) {
        let r = rect(10.0, y, w - 20.0, 38.0);
        let on = is_at(m, &row.place);
        lit |= on;
        if on {
            ui.raised(r, 10.0);
        }
        let color = if on { ui.look.accent } else { ui.look.dim };
        ui.glyph(row.icon, rect(r.x + 12.0, y, 20.0, 38.0), 19.0, color);
        let words = rect(r.x + 43.0, y, r.w - 52.0, 38.0);
        let weight = if on { 600 } else { 400 };
        ui.text(&row.name, words, 14.0, weight, ui.look.text);
        place_hit(ui, r, 10.0, row.place);
        y += 40.0;
    }
    y += 12.0;
    title(ui, t("Các ổ đĩa"), y);
    y += 30.0;
    let here = m.here().place.folder().and_then(drive_letter);
    for drive in &m.drives {
        let r = rect(10.0, y, w - 20.0, 58.0);
        if !lit && here == Some(drive.letter) {
            ui.p.fill(r, 10.0, ui.look.fill);
        }
        ui.glyph(
            icons::DISK,
            rect(r.x + 12.0, y + 8.0, 20.0, 22.0),
            19.0,
            ui.look.dim,
        );
        let free = if drive.total == 0 {
            t("chưa có đĩa").to_string()
        } else {
            tf("trống {}", &[&size(drive.free)])
        };
        let side = ui.width(&free, 12.0, 400);
        let line = rect(r.x + 43.0, y + 8.0, r.w - 55.0, 22.0);
        ui.text(
            &tf("Ổ {}", &[&drive.letter]),
            rect(line.x, line.y, line.w - side - 6.0, line.h),
            14.0,
            400,
            ui.look.text,
        );
        ui.right(&free, line, 12.0, 400, ui.look.dim);
        meter(
            ui,
            rect(line.x, y + 39.0, line.w, 5.0),
            drive.used_fraction(),
        );
        let place = Place::Folder(drive.root.clone());
        place_hit(ui, r, 10.0, place);
        y += 62.0;
    }
    y + scroll + 10.0
}
