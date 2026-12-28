use super::icons;
use super::kit::{Act, Panel, Tool, Ui};
use super::model::Model;
use super::pills::link_icon;
use crate::core::text::rate;
use crate::core::usage::Link;
use serde_json::Value;
use smooth_shapes::rect;
use winz_shared::t;

pub const WIDTH: f32 = 360.0;
const PAD: f32 = 16.0;
const GAP: f32 = 10.0;

/// Returns how high it is.
pub fn paint(ui: &mut Ui, m: &Model, w: f32) -> f32 {
    let look = ui.look;
    let inner = w - 2.0 * PAD;
    let mut y = PAD;
    ui.header(w, 52.0);

    let head = rect(PAD - 6.0, 9.0, inner + 12.0, 34.0);
    let (name, state) = match m.sample.link {
        Link::Cable => (t("Mạng dây"), t("Đã kết nối")),
        Link::Wifi => ("Wi-Fi", t("Đã kết nối")),
        Link::None => (t("Mạng"), t("Chưa kết nối")),
    };
    let icon = rect(PAD, head.y, 20.0, head.h);
    ui.glyph(link_icon(m.sample.link), icon, 20.0, look.accent);
    ui.text(
        name,
        rect(PAD + 30.0, head.y, 200.0, head.h),
        15.0,
        600,
        look.text,
    );
    ui.right(state, rect(PAD, head.y, inner, head.h), 13.0, 400, look.dim);
    ui.hit(head, 9.0, Act::Tool(Tool::Network));
    y += 36.0 + 14.0;

    let pair = rect(PAD, y, inner, 58.0).columns(2, 8.0);
    let rates = [
        (
            t("Tải về"),
            format!("↓ {}", rate(m.sample.down)),
            look.accent,
        ),
        (
            t("Tải lên"),
            format!("↑ {}", rate(m.sample.up)),
            look.second,
        ),
    ];
    for (r, (name, value, color)) in pair.into_iter().zip(rates) {
        ui.card(r);
        let words = rect(r.x + 12.0, r.y + 9.0, r.w - 16.0, 16.0);
        ui.text(name, words, 12.0, 400, look.dim);
        ui.text(
            &value,
            rect(words.x, r.y + 27.0, words.w, 22.0),
            17.0,
            600,
            color,
        );
    }
    y += 58.0 + GAP;

    if let Some(audio) = m.audio {
        let silent = audio.muted || audio.level <= 0.0;
        let icon = if silent { icons::MUTED } else { icons::SOUND };
        let level = if audio.muted { 0.0 } else { audio.level };
        ui.slider(
            rect(PAD, y, inner, 44.0),
            icon,
            Some(Act::Mute),
            level,
            Act::Volume,
        );
        y += 44.0 + GAP;
    }
    if let Some(level) = m.brightness {
        ui.slider(
            rect(PAD, y, inner, 44.0),
            icons::SUN,
            None,
            level,
            Act::Brightness,
        );
        y += 44.0 + GAP;
    }

    let tools = [
        ("Task Manager", icons::CPU, Act::Open(Panel::Tasks)),
        (t("Màn hình"), icons::SCREEN, Act::Tool(Tool::Screen)),
        ("Bluetooth", icons::BLUETOOTH, Act::Tool(Tool::Bluetooth)),
        (
            t("Cài đặt Win"),
            icons::GEAR,
            Act::Tool(Tool::WindowsSettings),
        ),
        (t("Bảng nhớ tạm"), icons::CLIP, Act::Tool(Tool::Clipboard)),
        (t("Khay hệ thống"), icons::APPS, Act::Open(Panel::Tray)),
    ];
    for (i, (name, icon, act)) in tools.into_iter().enumerate() {
        let row = rect(PAD, y + (i / 2) as f32 * 50.0, inner, 42.0);
        let r = row.columns(2, 8.0)[i % 2];
        ui.card(r);
        ui.glyph(icon, rect(r.x + 12.0, r.y, 18.0, r.h), 18.0, look.text);
        ui.text(
            name,
            rect(r.x + 40.0, r.y, r.w - 44.0, r.h),
            13.0,
            400,
            look.text,
        );
        ui.hit(r, 12.0, act);
    }
    y += 3.0 * 50.0 - 8.0 + GAP;

    y += 2.0;
    ui.footer(rect(0.0, y, w, 62.0));
    let lock = rect(PAD, y + 12.0, inner, 38.0);
    let (label, act) = (
        if m.bar.locked {
            t("Mở khoá vị trí pill")
        } else {
            t("Khoá vị trí pill")
        },
        Act::Set("lockPosition", Value::Bool(!m.bar.locked)),
    );
    if m.bar.locked {
        ui.p.fill(lock, 12.0, look.accent);
        ui.center(label, lock, 13.0, 600, look.on_accent);
        ui.hit(lock, 12.0, act);
    } else {
        ui.button(lock, label, act);
    }
    y + 62.0
}
