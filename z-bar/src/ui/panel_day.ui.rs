use super::icons;
use super::kit::{Act, Tool, Ui};
use super::model::Model;
use super::pills::sky_icon;
use crate::core::text::{month_grid, month_title, WEEK};
use crate::platform::notes::{now, Note};
use smooth_shapes::rect;
use winz_shared::{t, tf};

pub const WIDTH: f32 = 350.0;
const PAD: f32 = 16.0;
const SHOWN: usize = 5;
const HEAD: f32 = 74.0;

pub fn ago(seconds: i64) -> String {
    match seconds {
        ..60 => t("Vừa xong").to_string(),
        60..3600 => tf("{} phút", &[&(seconds / 60)]),
        3600..86_400 => tf("{} giờ", &[&(seconds / 3600)]),
        _ => tf("{} ngày", &[&(seconds / 86_400)]),
    }
}

pub fn paint(ui: &mut Ui, m: &Model, w: f32) -> f32 {
    let look = ui.look;
    let inner = w - 2.0 * PAD;
    let mut y = 12.0;
    ui.header(w, HEAD);
    let (year, month) = m.month;
    let title = month_title(year, month);
    ui.text(&title, rect(PAD, y, 180.0, 28.0), 18.0, 600, look.text);
    for (i, (icon, by)) in [(icons::RIGHT, 1), (icons::LEFT, -1)]
        .into_iter()
        .enumerate()
    {
        let b = rect(w - PAD - 28.0 - i as f32 * 32.0, y, 28.0, 28.0);
        ui.p.glyph(icon, b, 16.0, 2.0, look.text);
        ui.hit(b, 8.0, Act::Month(by));
    }
    y += 30.0;
    ui.text(
        &m.now.long_date(),
        rect(PAD, y, inner, 18.0),
        13.0,
        400,
        look.dim,
    );
    if let Some(weather) = m.weather.filter(|_| m.bar.weather) {
        let words = format!("{}, {}°C", weather.sky.name(), weather.celsius);
        let wide = ui.width(&words, 13.0, 400);
        let r = rect(PAD, y, inner, 18.0);
        ui.right(&words, r, 13.0, 400, look.dim);
        let icon = rect(r.right() - wide - 26.0, y, 18.0, 18.0);
        ui.glyph(sky_icon(weather.sky), icon, 17.0, look.accent);
    }
    y = HEAD + 12.0;

    let columns = rect(PAD, y, inner, 18.0).columns(7, 2.0);
    for (cell, name) in columns.iter().zip(WEEK.map(t)) {
        ui.center(name, *cell, 12.0, 400, look.dim);
    }
    y += 24.0;
    let today = (m.now.year, m.now.month) == m.month;
    for (i, (day, inside)) in month_grid(year, month).into_iter().enumerate() {
        let column = columns[i % 7];
        let r = rect(column.x, y + (i / 7) as f32 * 36.0, column.w, 34.0);
        let on = today && inside && day == m.now.day;
        let color = if on {
            ui.p.fill(r, 10.0, look.accent);
            look.on_accent
        } else if inside {
            look.text
        } else {
            look.faint.alpha(0.6)
        };
        ui.center(&day.to_string(), r, 13.0, if on { 600 } else { 400 }, color);
    }
    // Always as high as the longest month, so the panel does not jump while leafing through.
    y += 6.0 * 36.0 + 4.0;

    y += 6.0;
    // As far down as the panel goes.
    ui.footer(rect(0.0, y, w, 1000.0));
    y += 11.0;
    ui.text(
        t("Thông báo"),
        rect(PAD, y, 160.0, 26.0),
        13.0,
        600,
        look.text,
    );
    match &m.notes {
        None => no_access(ui, rect(PAD, y + 32.0, inner, 0.0)),
        Some(notes) if notes.is_empty() => {
            let r = rect(PAD, y + 30.0, inner, 22.0);
            ui.text(t("Không còn thông báo nào."), r, 13.0, 400, look.dim);
            y + 30.0 + 22.0 + PAD
        }
        Some(notes) => {
            let clear = rect(w - PAD - 64.0, y, 64.0, 26.0);
            ui.center(t("Xoá hết"), clear, 13.0, 600, look.accent);
            ui.hit(clear, 8.0, Act::ClearNotes);
            list(ui, m, notes, w, y + 34.0)
        }
    }
}

fn list(ui: &mut Ui, m: &Model, notes: &[Note], w: f32, mut y: f32) -> f32 {
    let look = ui.look;
    let time = now();
    for note in notes.iter().take(SHOWN) {
        let r = rect(PAD, y, w - 2.0 * PAD, 54.0);
        ui.card(r);
        let icon = rect(r.x + 11.0, r.cy() - 13.0, 26.0, 26.0);
        match m
            .icons
            .get(&note.app_id)
            .filter(|_| !note.app_id.is_empty())
        {
            Some(image) => ui.p.image_fit(&image, icon, 1.0),
            None => ui.glyph(icons::BELL, icon, 20.0, look.accent),
        }
        let age = ago(time - note.at);
        let wide = ui.width(&age, 12.0, 400);
        let top = rect(r.x + 48.0, r.y + 9.0, r.w - 60.0, 18.0);
        ui.right(&age, top, 12.0, 400, look.dim);
        ui.text(
            &note.title,
            rect(top.x, top.y, top.w - wide - 8.0, 18.0),
            13.0,
            600,
            look.text,
        );
        let below = if note.body.is_empty() {
            &note.app
        } else {
            &note.body
        };
        ui.text(
            below,
            rect(top.x, top.y + 18.0, top.w, 18.0),
            12.0,
            400,
            look.dim,
        );
        ui.hit(r, 12.0, Act::Note(note.id));
        y += 62.0;
    }
    if notes.len() > SHOWN {
        let r = rect(PAD, y, w - 2.0 * PAD, 30.0);
        let label = tf("Xem thêm {} thông báo", &[&(notes.len() - SHOWN)]);
        ui.center(&label, r, 13.0, 400, look.dim);
        ui.hit(r, 9.0, Act::Tool(Tool::Notifications));
        y += 38.0;
    }
    y - 8.0 + PAD
}

fn no_access(ui: &mut Ui, r: smooth_shapes::Rect) -> f32 {
    let words = rect(r.x, r.y, r.w, 18.0);
    let look = ui.look;
    ui.text(
        t("Windows chưa cho Z Bar đọc thông báo."),
        words,
        13.0,
        400,
        look.dim,
    );
    let b = rect(r.x, r.y + 28.0, r.w, 38.0);
    ui.button(
        b,
        t("Mở quyền thông báo"),
        Act::Tool(Tool::NotificationAccess),
    );
    b.bottom() + PAD
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_are_short() {
        assert_eq!(ago(-5), "Vừa xong");
        assert_eq!(ago(61), "1 phút");
        assert_eq!(ago(7300), "2 giờ");
        assert_eq!(ago(200_000), "2 ngày");
    }
}
