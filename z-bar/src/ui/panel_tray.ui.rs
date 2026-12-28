use super::icons;
use super::kit::{Act, Tool, Ui};
use super::model::{Model, TrayItem};
use smooth_shapes::{rect, Rect};
use winz_shared::t;

pub const WIDTH: f32 = 332.0;
const PAD: f32 = 16.0;
const COLUMNS: usize = 6;
const CELL: f32 = 50.0;
const PICTURE: f32 = 24.0;

/// Returns how high it is.
pub fn paint(ui: &mut Ui, m: &Model, w: f32) -> f32 {
    let look = ui.look;
    let inner = w - 2.0 * PAD;
    ui.header(w, 50.0);
    let title = rect(PAD, 0.0, inner, 50.0);
    ui.text(t("Khay hệ thống"), title, 15.0, 600, look.text);
    let mut y = 50.0 + 8.0;

    if m.tray.is_empty() {
        let words = rect(PAD, y, inner, CELL);
        let none = t("Chưa app nào báo icon cho khay");
        ui.center(none, words, 13.0, 400, look.dim);
        y += CELL;
    }
    for (i, item) in m.tray.iter().enumerate() {
        let (column, row) = (i % COLUMNS, i / COLUMNS);
        let cell = rect(
            PAD + column as f32 * CELL,
            y + row as f32 * CELL,
            CELL,
            CELL,
        );
        icon(ui, item, cell);
    }
    y += m.tray.len().div_ceil(COLUMNS) as f32 * CELL + 6.0;

    let caption = rect(PAD, y, inner, 50.0);
    ui.card(caption);
    let words = rect(PAD + 12.0, y + 7.0, inner - 24.0, 18.0);
    let over = m.tray.iter().find(|item| Some(item.id) == m.tray_over);
    let (first, second) = match over {
        Some(item) => (item.name.as_str(), item.more.as_str()),
        None => (
            t("Bấm để mở, bấm phải để xem menu"),
            t("Rê chuột lên icon để xem tên"),
        ),
    };
    let (weight, color) = if over.is_some() {
        (600, look.text)
    } else {
        (400, look.dim)
    };
    if second.is_empty() {
        ui.text(first, rect(words.x, y, words.w, 50.0), 13.0, weight, color);
    } else {
        ui.text(first, words, 13.0, weight, color);
        ui.text(second, words.offset(0.0, 18.0), 12.0, 400, look.dim);
    }
    y += 50.0 + 10.0;

    let windows = rect(PAD, y, inner, 38.0);
    let name = t("Mở khay của Windows");
    ui.button(windows, name, Act::Tool(Tool::Tray));
    y + 38.0 + PAD
}

fn icon(ui: &mut Ui, item: &TrayItem, cell: Rect) {
    let look = ui.look;
    let spot = cell.center(PICTURE, PICTURE);
    if let Some(picture) = &item.picture {
        ui.p.image_fit(picture, spot, 1.0);
    } else {
        ui.p.fill(spot, 7.0, look.accent.alpha(0.3));
        match item.name.chars().next() {
            Some(letter) => {
                let letter = letter.to_uppercase().to_string();
                ui.center(&letter, spot, 13.0, 600, look.text);
            }
            None => ui.glyph(icons::APPS, spot, 16.0, look.text),
        }
    }
    ui.hit(cell.center(44.0, 44.0), 11.0, Act::TrayIcon(item.id))
        .alt = Some(Act::TrayMenu(item.id));
}
