//! What stands on the pills. A pill is a list of items; the same list lies down or stands up.
use super::icons;
use super::kit::{Act, Panel, Ui};
use super::model::Model;
use crate::core::bar::Metric;
use crate::core::layout::PillId;
use crate::core::text::short_rate;
use crate::core::usage::Link;
use crate::platform::weather::Sky;
use smooth_compose::painter::Shared;
use smooth_shapes::{rect, Rect};
use winz_shared::t;

pub const PAD: f32 = 10.0;
pub const UPRIGHT: f32 = 60.0;
const TITLE: f32 = 140.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Line,
    Day {
        date: String,
        time: String,
    },
    Fact {
        icon: &'static str,
        text: String,
        act: Act,
    },
    Net {
        link: Link,
        down: String,
        up: String,
        muted: bool,
    },
    Button {
        icon: &'static str,
        act: Act,
        dot: bool,
    },
    Mark,
    App {
        key: String,
        windows: usize,
        active: bool,
    },
    More(usize),
    Title(String),
    Meter {
        metric: Metric,
        value: u32,
    },
}

pub fn link_icon(link: Link) -> &'static str {
    match link {
        Link::Cable => icons::CABLE,
        Link::Wifi => icons::WIFI,
        Link::None => icons::OFFLINE,
    }
}

pub fn metric_icon(metric: Metric) -> &'static str {
    match metric {
        Metric::Cpu => icons::CPU,
        Metric::Ram => icons::RAM,
        Metric::Gpu => icons::GPU,
        Metric::Net => icons::NET,
        Metric::Disk => icons::DISK,
    }
}

pub fn sky_icon(sky: Sky) -> &'static str {
    match sky {
        Sky::Clear => icons::SUN,
        Sky::Cloudy => icons::CLOUD,
        Sky::Rain | Sky::Snow => icons::RAIN,
        Sky::Storm => icons::STORM,
    }
}

/// `room` is how many app icons fit.
pub fn items(m: &Model, id: PillId, room: usize) -> Vec<Item> {
    match id {
        PillId::Controls => controls(m),
        PillId::Main => main(m, room),
        PillId::Usage => {
            let mut out = Vec::new();
            for &metric in &m.bar.usage {
                if !out.is_empty() {
                    out.push(Item::Line);
                }
                out.push(Item::Meter {
                    metric,
                    value: m.sample.value(metric).round() as u32,
                });
            }
            out
        }
    }
}

fn controls(m: &Model) -> Vec<Item> {
    let mut out = vec![Item::Day {
        date: m.now.short_date(),
        time: m.now.clock(),
    }];
    if let Some(weather) = m.weather.filter(|_| m.bar.weather) {
        out.push(Item::Fact {
            icon: sky_icon(weather.sky),
            text: format!("{}°", weather.celsius),
            act: Act::Open(Panel::Day),
        });
    }
    out.push(Item::Line);
    out.push(Item::Net {
        link: m.sample.link,
        down: short_rate(m.sample.down),
        up: short_rate(m.sample.up),
        muted: m.audio.is_none_or(|a| a.muted || a.level <= 0.0),
    });
    if let Some(battery) = m.battery {
        out.push(Item::Fact {
            icon: if battery.charging {
                icons::BOLT
            } else {
                icons::BATTERY
            },
            text: format!("{}%", battery.percent),
            act: Act::Open(Panel::Quick),
        });
    }
    out.push(Item::Line);
    out.push(Item::Button {
        icon: icons::BELL,
        act: Act::Open(Panel::Day),
        dot: m.unread,
    });
    out.push(Item::Button {
        icon: icons::GEAR,
        act: Act::Open(Panel::Settings),
        dot: false,
    });
    out.push(Item::Button {
        icon: if m.look.dark { icons::SUN } else { icons::MOON },
        act: Act::Light,
        dot: false,
    });
    out
}

fn main(m: &Model, room: usize) -> Vec<Item> {
    let mut out = vec![Item::Mark];
    if !m.apps.is_empty() {
        out.push(Item::Line);
    }
    let first = m.first_app.min(m.apps.len().saturating_sub(room));
    for app in m.apps.iter().skip(first).take(room) {
        out.push(Item::App {
            key: app.key.clone(),
            windows: app.wins.len(),
            active: app.wins.iter().any(|win| win.hwnd == m.active),
        });
    }
    if m.apps.len() > room {
        out.push(Item::More(m.apps.len() - room));
    }
    if m.bar.window_title {
        // Something always stands here, or the whole row would move with every click on the desktop.
        let title = match m.active_title.as_str() {
            "" => t("Màn hình nền"),
            title => title,
        };
        out.push(Item::Line);
        out.push(Item::Title(title.to_string()));
    }
    out
}

/// How long an item is along its pill.
pub fn length(item: &Item, upright: bool, words: &Shared) -> f32 {
    let w = |s: &str, size: f32, weight: u16| words.measure(s, size, weight, None).0.ceil();
    match item {
        Item::Line => 15.0,
        Item::Mark | Item::App { .. } | Item::More(_) => 42.0,
        Item::Button { .. } => 36.0,
        Item::Day { .. } if upright => 46.0,
        Item::Day { date, time } => 14.0 + w(date, 13.0, 400) + 8.0 + w(time, 14.0, 600),
        Item::Fact { .. } if upright => 48.0,
        Item::Fact { text, .. } => 14.0 + 18.0 + 6.0 + w(text, 13.0, 600),
        Item::Net { .. } if upright => 116.0,
        Item::Net { .. } => 14.0 + 18.0 + 8.0 + w("↓ 999K", 12.0, 600) + 12.0 + 19.0 + 12.0 + 17.0,
        Item::Title(_) if upright => 36.0,
        Item::Title(_) => 14.0 + 16.0 + 8.0 + TITLE,
        Item::Meter { .. } if upright => 78.0,
        Item::Meter { .. } => 14.0 + 18.0 + 8.0 + 22.0 + 8.0 + w("88%", 13.0, 600) + 4.0,
    }
}

pub fn total(items: &[Item], upright: bool, words: &Shared) -> f32 {
    items.iter().map(|i| length(i, upright, words)).sum::<f32>() + 2.0 * PAD
}

/// Paints everything but the icons of apps and the mark; those are pieces of their own, and
/// their places are returned in the order of the items.
pub fn paint(ui: &mut Ui, m: &Model, items: &[Item], upright: bool) -> Vec<Rect> {
    let area = ui.p.area();
    let mut at = PAD;
    let mut places = Vec::new();
    for item in items {
        let long = length(item, upright, ui.p.shared());
        let cell = if upright {
            rect(0.0, at, area.w, long)
        } else {
            rect(at, 0.0, long, area.h)
        };
        at += long;
        draw(ui, m, item, cell, upright);
        if matches!(item, Item::Mark | Item::App { .. }) {
            places.push(cell.center(40.0, 40.0));
        }
    }
    places
}

fn draw(ui: &mut Ui, m: &Model, item: &Item, cell: Rect, upright: bool) {
    let look = ui.look;
    let spot = if upright {
        cell.center(48.0, cell.h - 2.0)
    } else {
        cell.center(cell.w, 36.0)
    };
    match item {
        Item::Line => {
            let r = if upright {
                cell.center(32.0, 1.0)
            } else {
                cell.center(1.0, 22.0)
            };
            ui.line(rect(r.x.round(), r.y.round(), r.w, r.h));
        }
        Item::Day { date, time } => {
            if upright {
                let top = rect(cell.x, cell.y + 5.0, cell.w, 18.0);
                ui.center(time, top, 14.0, 600, look.text);
                ui.center(date, top.offset(0.0, 18.0), 12.0, 400, look.dim);
            } else {
                let inside = cell.inset(7.0, 0.0);
                ui.text(date, inside, 13.0, 400, look.dim);
                ui.right(time, inside, 14.0, 600, look.text);
            }
            ui.hit(spot, 9.0, Act::Open(Panel::Day));
        }
        Item::Fact { icon, text, act } => {
            if upright {
                let top = rect(cell.x, cell.y + 5.0, cell.w, 20.0);
                ui.glyph(icon, top, 18.0, look.text);
                ui.center(text, top.offset(0.0, 19.0), 12.0, 600, look.text);
            } else {
                ui.glyph(icon, rect(cell.x + 7.0, 0.0, 18.0, cell.h), 18.0, look.text);
                ui.right(text, cell.inset(7.0, 0.0), 13.0, 600, look.text);
            }
            ui.hit(spot, 9.0, act.clone());
        }
        Item::Net {
            link,
            down,
            up,
            muted,
        } => {
            let sound = if *muted { icons::MUTED } else { icons::SOUND };
            let (down, up) = (format!("↓ {down}"), format!("↑ {up}"));
            if upright {
                let row = |y: f32, h: f32| rect(cell.x, cell.y + y, cell.w, h);
                ui.glyph(link_icon(*link), row(6.0, 20.0), 18.0, look.text);
                ui.center(&down, row(29.0, 15.0), 12.0, 600, look.text);
                ui.center(&up, row(44.0, 15.0), 12.0, 400, look.dim);
                ui.glyph(sound, row(64.0, 20.0), 19.0, look.text);
                ui.p.glyph(icons::UP, row(88.0, 20.0), 17.0, 2.0, look.text);
            } else {
                let column = |x: f32, w: f32| rect(x, 0.0, w, cell.h);
                ui.glyph(
                    link_icon(*link),
                    column(cell.x + 7.0, 18.0),
                    18.0,
                    look.text,
                );
                let words = rect(cell.x + 33.0, cell.cy() - 14.0, 60.0, 14.0);
                ui.text(&down, words, 12.0, 600, look.text);
                ui.text(&up, words.offset(0.0, 14.0), 12.0, 400, look.dim);
                let end = cell.right() - 7.0;
                ui.glyph(sound, column(end - 48.0, 19.0), 19.0, look.text);
                ui.p.glyph(icons::UP, column(end - 17.0, 17.0), 17.0, 2.0, look.text);
            }
            ui.hit(spot, 9.0, Act::Open(Panel::Quick));
        }
        Item::Button { icon, act, dot } => {
            ui.glyph(icon, cell, 19.0, look.text);
            if *dot {
                ui.p.circle(cell.cx() + 7.5, cell.cy() - 7.0, 3.8, look.accent);
            }
            ui.hit(cell.center(34.0, 36.0_f32.min(cell.h)), 9.0, act.clone());
        }
        Item::Mark => {
            ui.hit(cell.center(40.0, 40.0), 9.0, Act::Open(Panel::Start));
        }
        Item::App {
            key,
            windows,
            active,
        } => {
            let r = cell.center(40.0, 40.0);
            if *active {
                ui.p.fill(r, 9.0, look.hover);
            }
            let long = match (*windows > 0, *active) {
                (false, _) => 0.0,
                (true, false) => 5.0,
                (true, true) => 16.0,
            };
            if long > 0.0 {
                let color = if *active { look.accent } else { look.faint };
                let y = r.bottom() - if upright { 1.0 } else { 0.0 };
                ui.p.fill(rect(r.cx() - long / 2.0, y - 1.0, long, 3.0), 1.5, color);
            }
            ui.hit(r, 9.0, Act::App(key.clone())).alt = Some(Act::AppPanel(key.clone()));
        }
        Item::More(n) => {
            let r = cell.center(34.0, 34.0);
            ui.p.fill(r, 9.0, look.fill);
            ui.center(&format!("+{n}"), r, 13.0, 600, look.text);
            ui.hit(r, 9.0, Act::MoreApps);
        }
        Item::Title(title) => {
            let dot = if upright {
                (cell.cx(), cell.cy())
            } else {
                (cell.x + 15.0, cell.cy())
            };
            ui.p.circle(dot.0, dot.1, 7.0, look.accent.alpha(0.26));
            ui.p.circle(dot.0, dot.1, 3.8, look.accent);
            if !upright {
                let words = rect(cell.x + 31.0, 0.0, TITLE, cell.h);
                ui.text(title, words, 13.0, 600, look.text);
            }
            if m.active_app().is_some() {
                ui.hit(spot, 9.0, Act::ActiveApp);
            }
        }
        Item::Meter { metric, value } => {
            let color = look.level(*value as f32);
            let share = *value as f32 / 100.0;
            let label = format!("{value}%");
            let (icon, ring) = if upright {
                let icon = rect(cell.x, cell.y + 6.0, cell.w, 18.0);
                (icon, (cell.cx(), cell.y + 40.0))
            } else {
                let icon = rect(cell.x + 7.0, 0.0, 18.0, cell.h);
                (icon, (icon.right() + 19.0, cell.cy()))
            };
            ui.p.glyph(metric_icon(*metric), icon, 18.0, 1.7, look.dim);
            ui.p.ring(ring.0, ring.1, 9.5, 3.0, share, color, look.line);
            if upright {
                let words = rect(cell.x, cell.y + 55.0, cell.w, 16.0);
                ui.center(&label, words, 12.0, 600, look.text);
            } else {
                let x = ring.0 + 15.0;
                let words = rect(x, 0.0, cell.right() - x, cell.h);
                ui.center(&label, words, 13.0, 600, look.text);
            }
            ui.hit(spot, 9.0, Act::Tasks(*metric));
        }
    }
}
