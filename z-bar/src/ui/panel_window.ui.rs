use super::icons;
use super::kit::{Act, Ui};
use super::model::Model;
use crate::core::apps::BarApp;
use smooth_shapes::{rect, Rect};
use winz_shared::{t, tf};

const PAD: f32 = 14.0;
const SHOWN: usize = 6;
const HEAD: f32 = 52.0;

pub fn width(app: Option<&BarApp>) -> f32 {
    match app.map_or(0, |app| app.wins.len()) {
        0 | 1 => 330.0,
        2 | 4 => 520.0,
        _ => 760.0,
    }
}

pub fn paint(ui: &mut Ui, m: &Model, app: &BarApp, w: f32) -> f32 {
    let look = ui.look;
    let inner = w - 2.0 * PAD;
    let mut y = 12.0;
    ui.header(w, HEAD);
    let source = m.source(app);
    if let Some(icon) = m.icons.get(&source) {
        ui.p.image_fit(&icon, rect(PAD, y + 1.0, 26.0, 26.0), 1.0);
    }
    let words = if app.pinned {
        t("Bỏ ghim")
    } else {
        t("Ghim vào thanh")
    };
    let pin_wide = ui.width(words, 12.0, 600) + 38.0;
    ui.text(
        &app.name,
        rect(PAD + 36.0, y, inner - 44.0 - pin_wide, 28.0),
        15.0,
        600,
        look.text,
    );
    let pin = rect(w - PAD - pin_wide, y - 1.0, pin_wide, 30.0);
    let color = if app.pinned {
        ui.p.fill(pin, 9.0, look.accent);
        look.on_accent
    } else {
        ui.raised(pin, 9.0);
        look.text
    };
    ui.glyph(
        icons::PIN,
        rect(pin.x + 7.0, pin.y, 18.0, pin.h),
        16.0,
        color,
    );
    let label = rect(pin.x + 29.0, pin.y, pin_wide, pin.h);
    ui.text(words, label, 12.0, 600, color);
    ui.hit(pin, 9.0, Act::PinBar(app.key.clone()));
    y = HEAD + 12.0;

    let n = app.wins.len().min(SHOWN);
    if n > 0 {
        let columns = match n {
            1 => 1,
            2 | 4 => 2,
            _ => 3,
        };
        let wide = rect(PAD, y, inner, 1.0).columns(columns, 10.0);
        let picture = if n == 1 { 160.0 } else { 134.0 };
        let high = 30.0 + picture;
        for (i, win) in app.wins.iter().take(n).enumerate() {
            let column = wide[i % columns];
            let r = rect(
                column.x,
                y + (i / columns) as f32 * (high + 10.0),
                column.w,
                high,
            );
            card(ui, r, &win.title, win.hwnd, win.hwnd == m.active);
        }
        y += n.div_ceil(columns) as f32 * (high + 10.0);
    }
    if app.wins.len() > SHOWN {
        let words = tf("và {} cửa sổ nữa", &[&(app.wins.len() - SHOWN)]);
        ui.center(&words, rect(PAD, y, inner, 20.0), 12.0, 400, look.dim);
        y += 28.0;
    }

    let all: Vec<isize> = app.wins.iter().map(|win| win.hwnd).collect();
    let mut buttons = Vec::new();
    if let [one] = all[..] {
        buttons.push((t("Thu nhỏ"), Act::Minimize(one)));
    }
    let open = if all.is_empty() {
        t("Mở")
    } else {
        t("Cửa sổ mới")
    };
    buttons.push((open, Act::Launch(source)));
    match all.len() {
        0 => {}
        1 => buttons.push((t("Đóng"), Act::CloseWindows(all))),
        _ => buttons.push((t("Đóng tất cả"), Act::CloseWindows(all))),
    }
    let cells = rect(PAD, y, inner, 38.0).columns(buttons.len(), 8.0);
    for (r, (label, act)) in cells.into_iter().zip(buttons) {
        ui.button(r, label, act);
    }
    y + 38.0 + PAD
}

fn card(ui: &mut Ui, r: Rect, title: &str, id: isize, active: bool) {
    let look = ui.look;
    ui.card(r);
    if active {
        ui.p.stroke(r, 12.0, 1.5, look.accent.alpha(0.7));
    }
    let words = rect(r.x + 10.0, r.y + 1.0, r.w - 44.0, 28.0);
    ui.text(title, words, 12.0, 400, look.dim);
    ui.hit(r, 12.0, Act::Activate(id));
    let close = rect(r.right() - 28.0, r.y + 3.0, 24.0, 24.0);
    ui.p.glyph(icons::CROSS, close, 14.0, 2.0, look.dim);
    ui.hit(close, 7.0, Act::CloseWindows(vec![id]));
    let picture = rect(r.x + 6.0, r.y + 30.0, r.w - 12.0, r.h - 36.0);
    ui.pictures.push((id, picture));
}
