//! The first page: drives and places as large tiles.
use super::bits::{meter, place_hit};
use super::icons;
use super::model::{Model, Ui};
use crate::core::place::{name_of, Place};
use crate::core::words::size;
use smooth_shapes::rect;
use winz_shared::{t, tf};

/// Returns how high all of it is.
pub fn paint(ui: &mut Ui, m: &Model, w: f32, scroll: f32) -> f32 {
    let pad = 22.0;
    let inner = w - 2.0 * pad;
    let mut y = 20.0 - scroll;
    let title = |ui: &Ui, words: &str, y: f32| {
        ui.text(words, rect(pad, y, inner, 28.0), 18.0, 600, ui.look.text);
    };
    title(ui, t("Các ổ đĩa"), y);
    y += 40.0;
    let columns = ((inner + 12.0) / 272.0).floor().max(1.0) as usize;
    for (i, drive) in m.drives.iter().enumerate() {
        let cells = rect(pad, y, inner, 96.0).columns(columns, 12.0);
        let r = cells[i % columns].offset(0.0, (i / columns) as f32 * 108.0);
        ui.p.fill(r, 16.0, ui.look.fill);
        ui.glyph(
            icons::DISK,
            rect(r.x + 14.0, r.y + 14.0, 30.0, 30.0),
            26.0,
            ui.look.accent,
        );
        let words = rect(r.x + 56.0, r.y + 12.0, r.w - 70.0, 20.0);
        ui.text(&drive.display_name(), words, 14.0, 600, ui.look.text);
        let free = if drive.total == 0 {
            t("Chưa có đĩa").to_string()
        } else {
            tf("Trống {} trên {}", &[&size(drive.free), &size(drive.total)])
        };
        ui.text(&free, words.offset(0.0, 21.0), 13.0, 400, ui.look.dim);
        let bar = rect(r.x + 16.0, r.y + 68.0, r.w - 32.0, 7.0);
        meter(ui, bar, drive.used_fraction());
        let place = Place::Folder(drive.root.clone());
        place_hit(ui, r, 16.0, place);
    }
    y += m.drives.len().div_ceil(columns) as f32 * 108.0 + 14.0;

    title(ui, t("Thư mục hay dùng"), y);
    y += 40.0;
    let known = [
        (icons::DESKTOP, t("Màn hình chính"), &m.known.desktop),
        (icons::DOWNLOAD, t("Tải xuống"), &m.known.downloads),
        (icons::DOC, t("Tài liệu"), &m.known.documents),
        (icons::IMAGE, t("Ảnh"), &m.known.pictures),
        (icons::MUSIC, t("Nhạc"), &m.known.music),
        (icons::FILM, "Video", &m.known.videos),
    ];
    let mut tiles: Vec<_> = known
        .into_iter()
        .filter_map(|(icon, name, path)| Some((icon, name.to_string(), path.clone()?)))
        .collect();
    let pins = m.saved.pins.iter();
    tiles.extend(pins.map(|pin| (icons::FOLDER, name_of(pin), pin.clone())));
    let columns = ((inner + 12.0) / 202.0).floor().max(1.0) as usize;
    let count = tiles.len();
    for (i, (icon, name, path)) in tiles.into_iter().enumerate() {
        let cells = rect(pad, y, inner, 60.0).columns(columns, 12.0);
        let r = cells[i % columns].offset(0.0, (i / columns) as f32 * 72.0);
        ui.p.fill(r, 14.0, ui.look.fill);
        ui.glyph(icon, rect(r.x + 14.0, r.y, 24.0, r.h), 22.0, ui.look.accent);
        ui.text(
            &name,
            rect(r.x + 50.0, r.y, r.w - 60.0, r.h),
            14.0,
            400,
            ui.look.text,
        );
        let place = Place::Folder(path);
        place_hit(ui, r, 14.0, place);
    }
    y += count.div_ceil(columns) as f32 * 72.0 + 10.0;
    y + scroll
}
