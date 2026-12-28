//! Tabs, the address and the search.
use super::bits::{place_hit, tool, typed};
use super::icons;
use super::model::{Act, Model, Ui, What};
use crate::core::geometry::View;
use crate::core::place::Place;
use smooth_shapes::{rect, Rect};
use winz_shared::tf;

const TOOL: f32 = 38.0;

fn place_icon(place: &Place) -> &'static str {
    match place {
        Place::Home => icons::HOME,
        Place::Bin => icons::TRASH,
        Place::Folder(path) if path.parent().is_none() => icons::DISK,
        Place::Folder(_) => icons::FOLDER,
    }
}

/// Returns where the button to maximize is: Windows shows its layouts there.
pub fn paint(ui: &mut Ui, m: &Model, w: f32) -> Rect {
    let mut right = w - 10.0;
    let mut maximize = Rect::default();
    let bigger = if m.zoomed {
        icons::BACK_SIZE
    } else {
        icons::SQUARE
    };
    let buttons = [
        (icons::CLOSE, Act::Close),
        (bigger, Act::Maximize),
        (icons::MIN, Act::Minimize),
        (icons::GEAR, Act::Settings),
    ];
    for (icon, act) in buttons {
        right -= TOOL;
        let r = rect(right, 8.0, TOOL, TOOL);
        if act == Act::Maximize {
            maximize = r;
        }
        let size = if act == Act::Settings { 19.0 } else { 17.0 };
        ui.glyph(icon, r, size, ui.look.dim);
        ui.hit(r, 10.0, act);
        right -= 2.0;
    }
    tabs(ui, m, right - 12.0);
    tools(ui, m, w);
    ui.line(rect(0.0, 107.0, w, 1.0));
    maximize
}

fn tabs(ui: &mut Ui, m: &Model, end: f32) {
    let n = m.tabs.len() as f32;
    let room = end - 12.0 - TOOL - 6.0;
    let wide = ((room - (n - 1.0) * 4.0) / n).clamp(52.0, 210.0);
    let mut x = 12.0;
    for (i, tab) in m.tabs.iter().enumerate() {
        let r = rect(x, 8.0, wide, 38.0);
        if r.right() > end - TOOL {
            break;
        }
        let on = i == m.tab;
        if on {
            ui.p.fill(r, 11.0, ui.look.fill);
        }
        ui.hit(r, 11.0, Act::Tab(i));
        let icon = rect(r.x + 10.0, r.y, 20.0, r.h);
        ui.glyph(place_icon(&tab.place), icon, 18.0, ui.look.accent);
        let closes = wide >= 110.0 && m.tabs.len() > 1;
        let end = if closes { 34.0 } else { 10.0 };
        let words = rect(r.x + 38.0, r.y, r.w - 38.0 - end, r.h);
        let (weight, color) = if on {
            (600, ui.look.text)
        } else {
            (400, ui.look.dim)
        };
        ui.text(&tab.place.title(), words, 14.0, weight, color);
        if closes {
            let x = rect(r.right() - 31.0, r.y + 6.0, 26.0, 26.0);
            ui.glyph(icons::CLOSE, x, 13.0, ui.look.dim);
            ui.hit(x, 8.0, Act::CloseTab(i));
        }
        x += wide + 4.0;
    }
    tool(ui, rect(x, 8.0, TOOL, 38.0), icons::PLUS, Act::NewTab, true);
}

fn tools(ui: &mut Ui, m: &Model, w: f32) {
    let y = 54.0;
    let tab = m.here();
    let steps = [
        (icons::LEFT, Act::Back, tab.previous().is_some()),
        (icons::RIGHT, Act::Ahead, tab.next().is_some()),
        (icons::UP, Act::Up, tab.place.up().is_some()),
    ];
    let mut x = 14.0;
    for (icon, act, able) in steps {
        tool(ui, rect(x, y + 2.0, TOOL, TOOL), icon, act, able);
        x += TOOL + 2.0;
    }
    let mut right = w - 14.0;
    if tab.place != Place::Home {
        right -= TOOL;
        let r = rect(right, y + 2.0, TOOL, TOOL);
        if m.settings.preview {
            ui.p.fill(r, 10.0, ui.look.fill);
        }
        let color = if m.settings.preview {
            ui.look.accent
        } else {
            ui.look.text
        };
        ui.glyph(icons::PANE, r, 19.0, color);
        ui.hit(r, 10.0, Act::Preview);
        right -= 8.0 + 2.0 * 38.0 + 6.0;
        let both = rect(right, y, 2.0 * 38.0 + 6.0, 42.0);
        ui.p.fill(both, 12.0, ui.look.fill);
        for (i, (icon, view)) in [(icons::LIST, View::List), (icons::GRID, View::Grid)]
            .into_iter()
            .enumerate()
        {
            let r = rect(both.x + 3.0 + i as f32 * 38.0, y + 3.0, 38.0, 36.0);
            let on = tab.view == view;
            if on {
                ui.p.fill(r, 9.0, ui.look.accent);
            }
            let color = if on { ui.look.on_accent } else { ui.look.text };
            ui.glyph(icon, r, 18.0, color);
            ui.hit(r, 9.0, Act::View(view));
        }
        right -= 8.0;
        if tab.place.folder().is_some() {
            let wide = (w * 0.24).clamp(150.0, 280.0);
            right -= wide;
            search(ui, m, rect(right, y, wide, 42.0));
            right -= 8.0;
        }
    }
    address(ui, m, rect(x + 6.0, y, right - x - 6.0, 42.0));
}

fn search(ui: &mut Ui, m: &Model, r: Rect) {
    ui.p.fill(r, 12.0, ui.look.fill);
    ui.hit(r, 12.0, Act::Search);
    let icon = rect(r.x + 10.0, r.y, 20.0, r.h);
    let on = m.typing(&What::Search);
    let color = if on.is_some() {
        ui.p.stroke(r, 12.0, 1.0, ui.look.accent.alpha(0.6));
        ui.look.accent
    } else {
        ui.look.dim
    };
    ui.p.glyph(icons::SEARCH, icon, 17.0, 2.0, color);
    let tab = m.here();
    let query = tab.query.text();
    let clear = if query.is_empty() { 10.0 } else { 36.0 };
    let words = rect(r.x + 38.0, r.y, r.w - 38.0 - clear, r.h);
    if query.is_empty() {
        let hint = tf("Tìm trong {}", &[&tab.place.title()]);
        ui.text(&hint, words, 14.0, 400, ui.look.faint);
    } else {
        let x = rect(r.right() - 34.0, r.y + 7.0, 28.0, 28.0);
        ui.glyph(icons::CLOSE, x, 13.0, ui.look.dim);
        ui.hit(x, 8.0, Act::ClearSearch);
    }
    match on {
        Some(typing) => typed(ui, m, typing, words, 14.0),
        None => ui.text(&query, words, 14.0, 400, ui.look.text),
    }
}

fn address(ui: &mut Ui, m: &Model, r: Rect) {
    ui.p.fill(r, 12.0, ui.look.fill);
    ui.hit(r, 12.0, Act::Address);
    if let Some(typing) = m.typing(&What::Address) {
        let wrong = typing.trouble.is_some();
        let edge = if wrong { ui.look.bad } else { ui.look.accent };
        ui.p.stroke(r, 12.0, 1.0, edge.alpha(0.7));
        let note = typing.trouble.as_deref().unwrap_or("");
        let taken = if wrong {
            ui.width(note, 13.0, 400) + 16.0
        } else {
            0.0
        };
        let words = rect(r.x + 14.0, r.y, r.w - 28.0 - taken, r.h);
        typed(ui, m, typing, words, 14.0);
        let end = rect(r.right() - taken - 2.0, r.y, taken, r.h);
        ui.text(note, end, 13.0, 400, ui.look.bad);
        return;
    }
    let crumbs = m.here().place.crumbs();
    let last = crumbs.len() - 1;
    let width = |ui: &Ui, i: usize| {
        let weight = if i == last { 600 } else { 400 };
        ui.width(&crumbs[i].0, 14.0, weight) + 18.0
    };
    // The end of the way matters most; what does not fit is left out at the start.
    let room = r.w - 16.0;
    let mut first = last;
    let mut used = width(ui, last).min(room);
    while first > 0 {
        let more = width(ui, first - 1) + 18.0;
        if used + more > room {
            break;
        }
        used += more;
        first -= 1;
    }
    let mut x = r.x + 5.0;
    for (i, (name, place)) in crumbs.iter().enumerate().skip(first) {
        if i > first {
            let gap = rect(x, r.y, 18.0, r.h);
            ui.p.glyph(icons::RIGHT, gap, 12.0, 2.2, ui.look.faint);
            x += 18.0;
        }
        let b = rect(x, r.y + 5.0, width(ui, i).min(r.right() - x - 5.0), 32.0);
        let (weight, color) = if i == last {
            (600, ui.look.text)
        } else {
            (400, ui.look.dim)
        };
        ui.text(name, b.inset(9.0, 0.0), 14.0, weight, color);
        if i != last {
            place_hit(ui, b, 8.0, place.clone());
        }
        x = b.right();
    }
}
