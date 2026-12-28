//! The preview at the right and the line at the bottom.
use super::bits::{action, draw_icon};
use super::list::{date, size_of};
use super::model::{Act, Deed, Model, Ui, Wish};
use crate::core::item::Kind;
use crate::core::place::{drive_letter, name_of, Place};
use crate::core::words::{count, size};
use smooth_compose::{Align, TextStyle};
use smooth_shapes::rect;
use winz_shared::{t, tf};

pub fn preview(ui: &mut Ui, m: &Model, w: f32, h: f32) {
    ui.p.fill(rect(0.0, 0.0, w, h), 0.0, ui.look.well);
    ui.line(rect(0.0, 0.0, 1.0, h));
    let pad = 18.0;
    let inner = w - 2.0 * pad;
    let tab = m.here();
    let picked = tab.picks.len();
    let Some(item) = tab.main().filter(|_| picked == 1) else {
        let words = if picked > 1 {
            let all: u64 = tab.picked().iter().map(|item| item.size).sum();
            let files = tab.picked().iter().all(|item| !item.is_folder);
            if files {
                tf("Đang chọn {} mục, tổng {}", &[&count(picked), &size(all)])
            } else {
                tf("Đang chọn {} mục", &[&count(picked)])
            }
        } else {
            t("Chọn một file để xem trước").into()
        };
        let r = rect(pad, h * 0.42, inner, 24.0);
        ui.center(&words, r, 13.0, 400, ui.look.dim);
        return;
    };
    let spot = rect(pad, pad, inner, 178.0);
    let big = match item.kind() {
        Kind::Folder | Kind::Program => None,
        _ => m
            .pictures
            .get(&item.path(), item.modified, Wish::Content, 268.0),
    };
    match (&big, item.kind()) {
        (Some(image), Kind::Image | Kind::Video) => ui.p.image(image, spot, 14.0, 1.0),
        (Some(image), _) => ui.p.image_fit(image, spot, 1.0),
        (None, Kind::Program) => {
            match m
                .pictures
                .get(&item.path(), item.modified, Wish::Icon, 96.0)
            {
                Some(image) => ui.p.image_fit(&image, spot.center(96.0, 96.0), 1.0),
                None => draw_icon(ui, item, spot, 92.0, 1.0),
            }
        }
        _ => draw_icon(ui, item, spot, 92.0, 1.0),
    }
    let mut y = spot.bottom() + 16.0;
    let name = item.shown(m.settings.extensions);
    let high = ui.p.height(name, 17.0, 600, inner).min(69.0);
    let style = TextStyle {
        size: 17.0,
        weight: 600,
        align: Align::Left,
        color: ui.look.text,
        wrap: true,
    };
    ui.p.text(name, rect(pad, y, inner, high), style);
    y += high + 3.0;
    ui.text(
        &item.type_name(),
        rect(pad, y, inner, 20.0),
        13.0,
        400,
        ui.look.dim,
    );
    y += 34.0;
    let bin = tab.place == Place::Bin;
    let facts = [
        (
            if item.is_folder {
                t("Bên trong")
            } else {
                t("Kích thước")
            },
            size_of(m, item),
        ),
        (
            if bin {
                t("Ngày xoá")
            } else {
                t("Sửa lần cuối")
            },
            date(m, item),
        ),
        (
            if bin {
                t("Vị trí cũ")
            } else {
                t("Nằm trong")
            },
            name_of(&item.folder),
        ),
    ];
    for (label, words) in facts {
        if words.is_empty() {
            continue;
        }
        ui.text(label, rect(pad, y, 96.0, 22.0), 13.0, 400, ui.look.dim);
        ui.text(
            &words,
            rect(pad + 96.0, y, inner - 96.0, 22.0),
            13.0,
            400,
            ui.look.text,
        );
        y += 27.0;
    }
    y += 12.0;
    if y + 42.0 <= h {
        let r = rect(pad, y, inner, 42.0);
        if bin {
            action(ui, r, t("Khôi phục"), Act::Do(Deed::Restore));
        } else {
            action(ui, r, t("Mở"), Act::Do(Deed::Open));
        }
    }
}

pub fn status(ui: &mut Ui, m: &Model, w: f32, h: f32) {
    ui.footer(rect(0.0, 0.0, w, h));
    let tab = m.here();
    let r = rect(16.0, 1.0, w - 32.0, h - 1.0);
    if tab.place != Place::Home {
        let mut words = tf("{} mục", &[&(count(tab.len()))]);
        if tab.searching {
            words.push_str(t(", đang tìm trong các thư mục con…"));
        }
        let picked = tab.picks.len();
        if picked > 0 {
            words.push_str(&tf(", đang chọn {}", &[&count(picked)]));
        }
        ui.text(&words, r, 13.0, 400, ui.look.dim);
    }
    if let Some(trouble) = m.typing.as_ref().and_then(|t| t.trouble.as_deref()) {
        ui.center(trouble, r, 13.0, 600, ui.look.bad);
    }
    let letter = tab.place.folder().and_then(drive_letter);
    let drive = m.drives.iter().find(|d| Some(d.letter) == letter);
    if let Some(drive) = drive {
        let words = tf(
            "Còn trống {} trên ổ {}",
            &[&size(drive.free), &drive.letter],
        );
        ui.right(&words, r, 13.0, 400, ui.look.dim);
    }
}
