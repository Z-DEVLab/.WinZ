//! The Task Manager: what runs, and how busy the computer is.
use super::icons;
use super::kit::{Act, Ui};
use super::model::{Model, Shown, TaskTab};
use super::panel_performance;
use super::panel_start::cut;
use crate::core::text::{count, percent, rank, rate, size};
use crate::core::usage::{can_end, Column, ProcRow, RawProc};
use smooth_shapes::{rect, Rect};
use winz_shared::t;

pub const WIDTH: f32 = 980.0;
pub const HEIGHT: f32 = 660.0;
pub const HEAD: f32 = 60.0;
const ROW: f32 = 34.0;
const PAD: f32 = 18.0;
const TOP: f32 = 46.0;
fn columns() -> [(Column, &'static str, f32); 7] {
    [
        (Column::Name, t("Tên"), 0.32),
        (Column::Cpu, "CPU", 0.09),
        (Column::Ram, "RAM", 0.11),
        (Column::Disk, t("Ổ đĩa"), 0.12),
        (Column::Gpu, "GPU", 0.09),
        (Column::Threads, t("Luồng"), 0.09),
        (Column::Handles, "Handle", 0.10),
    ]
}

/// A line of the table: an app, or one process of an app that is unfolded.
pub enum Line<'a> {
    App(&'a ProcRow),
    One(&'a RawProc),
}

fn is_open_app(m: &Model, exe: &str) -> bool {
    m.apps
        .iter()
        .flat_map(|app| &app.wins)
        .any(|win| win.exe.eq_ignore_ascii_case(exe))
}

pub fn lines(m: &Model) -> Vec<Line<'_>> {
    let mut out = Vec::new();
    for row in &m.rows {
        let wanted = match m.shown {
            Shown::All => true,
            Shown::Apps => is_open_app(m, &row.exe),
            Shown::Background => !is_open_app(m, &row.exe),
        };
        if !wanted || rank(&row.name, &m.query).is_none() {
            continue;
        }
        out.push(Line::App(row));
        if row.members.len() > 1 && m.unfolded.contains(&row.exe) {
            out.extend(row.members.iter().map(Line::One));
        }
    }
    out
}

pub fn paint(ui: &mut Ui, m: &Model, w: f32, h: f32) {
    let look = ui.look;
    ui.header(w, HEAD);
    let title = "Task Manager";
    ui.text(title, rect(PAD, 0.0, 140.0, HEAD), 18.0, 600, look.text);
    let tabs = [
        (t("Tiến trình"), TaskTab::Processes),
        (t("Hiệu năng"), TaskTab::Performance),
    ]
    .map(|(name, tab)| (name, m.tab == tab, Act::Tab(tab)));
    ui.segments(rect(PAD + 142.0, 12.0, 220.0, 36.0), &tabs);

    let close = rect(w - 48.0, 12.0, 36.0, 36.0);
    ui.p.glyph(icons::CROSS, close, 18.0, 2.0, look.text);
    ui.hit(close, 10.0, Act::Close);
    let native = rect(close.x - 10.0 - 160.0, 12.0, 160.0, 36.0);
    ui.button(native, t("Mở bản của Windows"), Act::WindowsTaskManager);
    match m.tab {
        TaskTab::Processes => {
            let left = PAD + 142.0 + 220.0 + 14.0;
            let field = rect(left, 12.0, native.x - 10.0 - left, 36.0);
            ui.field(field, &m.query, t("Tìm tiến trình"), false);
            let band = rect(0.0, HEAD, w, TOP + 12.0);
            ui.p.fill(band, 0.0, look.well);
            ui.line(rect(0.0, band.bottom(), w, 1.0));
            processes(ui, m, rect(PAD, HEAD + 6.0, w - 2.0 * PAD, h - HEAD - 6.0));
        }
        TaskTab::Performance => {
            panel_performance::paint(ui, m, rect(0.0, HEAD + 1.0, w, h - HEAD - 1.0));
        }
    }
}

fn total(m: &Model, column: Column) -> String {
    let s = &m.sample;
    let whole = |value: f32| format!("{value:.0}%");
    let known = |value: Option<f32>| value.map_or("–".to_string(), whole);
    let details = s.details.as_ref();
    match column {
        Column::Name => String::new(),
        Column::Cpu => whole(s.cpu),
        Column::Ram => whole(s.ram),
        Column::Disk => known(s.disk),
        Column::Gpu => known(s.gpu),
        Column::Threads => details.map_or(String::new(), |d| count(d.threads.into())),
        Column::Handles => details.map_or(String::new(), |d| count(d.handles.into())),
    }
}

fn processes(ui: &mut Ui, m: &Model, r: Rect) {
    let look = ui.look;
    let mut cells = [Rect::default(); 7];
    let mut x = r.x;
    for (cell, (column, name, share)) in cells.iter_mut().zip(columns()) {
        *cell = rect(x, r.y, (r.w * share).round(), TOP);
        x = cell.right();
        let on = m.order.by == column;
        if on {
            ui.p.fill(cell.inset(3.0, 0.0), 9.0, look.accent.alpha(0.16));
        }
        let color = if on { look.accent } else { look.dim };
        let weight = if on { 600 } else { 400 };
        let arrow = if m.order.rising {
            icons::UP
        } else {
            icons::DOWN
        };
        if column == Column::Name {
            let options = [
                (t("Tất cả"), Shown::All),
                (t("Đang mở"), Shown::Apps),
                (t("Chạy nền"), Shown::Background),
            ]
            .map(|(name, which)| (name, m.shown == which, Act::Show(which)));
            let label = rect(cell.x + 10.0, cell.y + 1.0, 60.0, TOP);
            ui.text(t(name), label, 13.0, weight, color);
            ui.hit(
                rect(cell.x + 3.0, cell.y, 60.0, TOP),
                9.0,
                Act::Sort(column),
            );
            if on {
                let at = rect(cell.x + 40.0, cell.y, 16.0, TOP);
                ui.p.glyph(arrow, at, 13.0, 2.2, look.accent);
            }
            let words: Vec<(&str, bool, Act)> = options.into();
            let left = cell.x + 66.0;
            ui.segments(
                rect(left, cell.y + 7.0, cell.right() - left - 6.0, 32.0),
                &words,
            );
            continue;
        }
        let inside = rect(cell.x, cell.y + 5.0, cell.w - 12.0, 20.0);
        ui.right(&total(m, column), inside, 15.0, 600, look.text);
        let label = rect(cell.x, cell.y + 24.0, cell.w - 12.0, 17.0);
        ui.right(t(name), label, 12.0, weight, color);
        if on {
            let left = label.right() - ui.width(t(name), 12.0, 600) - 18.0;
            let at = rect(left, label.y, 14.0, label.h);
            ui.p.glyph(arrow, at, 12.0, 2.2, look.accent);
        }
        ui.hit(cell.inset(3.0, 0.0), 9.0, Act::Sort(column));
    }

    let view = rect(r.x, r.y + TOP + 7.0, r.w, r.h - TOP - 7.0);
    let list = lines(m);
    if list.is_empty() {
        let words = if m.rows.is_empty() {
            t("Đang đọc…")
        } else {
            t("Không có tiến trình nào khớp.")
        };
        let at = rect(view.x + 10.0, view.y + 4.0, view.w, 24.0);
        ui.text(words, at, 13.0, 400, look.dim);
        return;
    }
    let shift = m.scroll_by(list.len() as f32 * ROW - view.h);
    let most = Most::of(&m.rows);
    ui.p.clip(view);
    for (i, line) in list.iter().enumerate() {
        let at = rect(view.x, view.y + i as f32 * ROW - shift, view.w, ROW);
        if at.bottom() < view.y || at.y > view.bottom() {
            continue;
        }
        if i > 0 {
            let soft = look.line.alpha(look.line.a * 0.5);
            ui.p.fill(rect(at.x, at.y, at.w, 1.0), 0.0, soft);
        }
        let place = |i: usize| rect(cells[i].x, at.y, cells[i].w, ROW);
        let end = rect(
            cells[6].right() + 4.0,
            at.y + 3.0,
            r.right() - cells[6].right() - 4.0,
            ROW - 6.0,
        );
        match line {
            Line::App(row) => {
                app(ui, m, row, at, cells[0], view);
                let values = [
                    f64::from(row.cpu),
                    row.ram as f64,
                    row.io,
                    f64::from(row.gpu),
                    f64::from(row.threads),
                    f64::from(row.handles),
                ];
                numbers(ui, values, &most, &place, 1.0);
                if row.can_end {
                    stop(ui, m, Act::End(row.exe.clone()), end, view);
                }
            }
            Line::One(one) => {
                let words = format!("PID {}", one.pid);
                let name = rect(at.x + 62.0, at.y, cells[0].w - 66.0, ROW);
                ui.text(&words, name, 12.0, 400, look.dim);
                let values = [
                    f64::from(one.cpu),
                    one.ram as f64,
                    one.io,
                    f64::from(one.gpu),
                    f64::from(one.threads),
                    f64::from(one.handles),
                ];
                numbers(ui, values, &most, &place, 0.45);
                if can_end(&one.exe) {
                    stop(ui, m, Act::EndOne(one.pid, one.started), end, view);
                }
            }
        }
    }
    ui.p.unclip();
}

fn app(ui: &mut Ui, m: &Model, row: &ProcRow, line: Rect, cell: Rect, view: Rect) {
    let look = ui.look;
    if row.members.len() > 1 {
        let arrow = if m.unfolded.contains(&row.exe) {
            icons::DOWN
        } else {
            icons::RIGHT
        };
        let at = rect(line.x + 4.0, line.y, 18.0, ROW);
        ui.p.glyph(arrow, at, 13.0, 2.0, look.dim);
        let seen = cut(rect(line.x, line.y + 2.0, cell.w, ROW - 3.0), view);
        if seen.h > 6.0 {
            ui.hit(seen, 8.0, Act::Unfold(row.exe.clone()));
        }
    }
    let spot = rect(line.x + 28.0, line.cy() - 11.0, 22.0, 22.0);
    match m.icons.get(&row.exe) {
        Some(icon) => ui.p.image_fit(&icon, spot, 1.0),
        None if m.icons.missing(&row.exe) => ui.glyph(icons::CPU, spot, 17.0, look.faint),
        None => {}
    }
    let name = if row.members.len() > 1 {
        format!("{} ({})", row.name, row.members.len())
    } else {
        row.name.clone()
    };
    let words = rect(line.x + 58.0, line.y, cell.w - 62.0, ROW);
    ui.p.clip(rect(words.x, view.y, words.w, view.h));
    ui.text(&name, words, 13.0, 400, look.text);
    ui.p.unclip();
}

/// The most of every column; it gets the strongest colour.
struct Most([f64; 6]);

impl Most {
    fn of(rows: &[ProcRow]) -> Self {
        let most = |least: f64, of: fn(&ProcRow) -> f64| rows.iter().map(of).fold(least, f64::max);
        Self([
            most(8.0, |row| row.cpu.into()),
            most((1u64 << 30) as f64, |row| row.ram as f64),
            most(2e6, |row| row.io),
            most(8.0, |row| row.gpu.into()),
            most(400.0, |row| row.threads.into()),
            most(20_000.0, |row| row.handles.into()),
        ])
    }
}

fn numbers(ui: &Ui, values: [f64; 6], most: &Most, place: &dyn Fn(usize) -> Rect, strong: f32) {
    let look = ui.look;
    let words = [
        percent(values[0] as f32),
        size(values[1] as u64),
        rate(values[2]),
        percent(values[3] as f32),
        count(values[4] as u64),
        count(values[5] as u64),
    ];
    for (i, text) in words.into_iter().enumerate() {
        let heat = (values[i] / most.0[i]).clamp(0.0, 1.0) as f32;
        let cell = place(i + 1).inset(3.0, 3.0);
        ui.p.fill(cell, 7.0, look.accent.alpha(0.46 * heat * strong));
        ui.right(&text, cell.inset(9.0, 0.0), 13.0, 400, look.text);
    }
}

fn stop(ui: &mut Ui, m: &Model, act: Act, b: Rect, view: Rect) {
    let look = ui.look;
    let (label, color) = if m.is_armed(&act) {
        ui.p.fill(b, 8.0, look.bad);
        (t("Tắt thật?"), look.on_bad)
    } else {
        (t("Tắt"), look.bad)
    };
    ui.center(label, b, 13.0, 600, color);
    let seen = cut(b, view);
    if seen.h > 8.0 {
        ui.hit(seen, 8.0, act);
    }
}
