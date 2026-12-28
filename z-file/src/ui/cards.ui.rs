//! What floats over the window: the actions, the menu, the settings, questions and running work.
use super::bits::action;
use super::icons;
use super::model::{Act, Card, Deed, Job, JobState, MenuItem, Model, Ui};
use crate::core::place::Place;
use crate::core::settings::manifest;
use crate::core::words::{left, size};
use crate::services::jobs::Answer;
use smooth_compose::{Align, TextStyle};
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::sync::PoisonError;
use winz_glass::settings::{self, Page};
use winz_shared::{t, tf};

pub const DOCK_H: f32 = 54.0;
const MENU_W: f32 = 268.0;
const DIALOG_W: f32 = 400.0;
pub const JOBS_W: f32 = 400.0;
pub const JOB_H: f32 = 78.0;

struct Tool {
    icon: &'static str,
    label: String,
    deed: Deed,
    bad: bool,
}

/// What can be done right now.
fn dock_tools(m: &Model) -> Vec<Tool> {
    let tool = |icon, label: &str, deed| Tool {
        icon,
        label: label.into(),
        deed,
        bad: false,
    };
    let bad = |icon, label: &str, deed| Tool {
        bad: true,
        ..tool(icon, label, deed)
    };
    let tab = m.here();
    let picked = tab.picks.len();
    if tab.place == Place::Bin {
        return match (picked, tab.len()) {
            (_, 0) => Vec::new(),
            (0, _) => vec![bad(icons::TRASH, t("Dọn sạch Thùng rác"), Deed::EmptyBin)],
            _ => vec![
                tool(icons::REFRESH, t("Khôi phục"), Deed::Restore),
                bad(icons::TRASH, t("Xoá hẳn"), Deed::Destroy),
            ],
        };
    }
    let mut out = Vec::new();
    if picked > 0 {
        out.push(tool(icons::COPY, t("Sao chép"), Deed::Copy));
        out.push(tool(icons::MOVE, t("Di chuyển"), Deed::Cut));
        if picked == 1 {
            out.push(tool(icons::RENAME, t("Đổi tên"), Deed::Rename));
        }
        let zip = picked == 1 && tab.main().is_some_and(is_zip);
        if zip {
            out.push(tool(icons::ZIP, t("Giải nén"), Deed::Unpack));
        } else {
            out.push(tool(icons::ZIP, t("Nén"), Deed::Pack));
        }
    }
    if let (Some((files, _)), true) = (&m.clip, tab.place.folder().is_some()) {
        let label = tf("Dán {} mục", &[&files.len()]);
        out.push(tool(icons::PASTE, &label, Deed::Paste));
    }
    if picked > 0 {
        out.push(bad(icons::TRASH, t("Xoá"), Deed::Delete));
    }
    out
}

pub fn is_zip(item: &crate::core::item::Item) -> bool {
    item.extension().eq_ignore_ascii_case("zip")
}

fn tool_width(measure: &dyn Fn(&str, f32, u16) -> f32, tool: &Tool, short: bool) -> f32 {
    if short {
        44.0
    } else {
        measure(&tool.label, 14.0, 400).ceil() + 50.0
    }
}

/// The width it needs; `None` when there is nothing to do. The second value says that only icons fit.
pub fn dock_width(
    measure: &dyn Fn(&str, f32, u16) -> f32,
    m: &Model,
    room: f32,
) -> Option<(f32, bool)> {
    let tools = dock_tools(m);
    if tools.is_empty() {
        return None;
    }
    let long = |short: bool| {
        12.0 + tools
            .iter()
            .map(|tool| tool_width(measure, tool, short) + 2.0)
            .sum::<f32>()
    };
    let full = long(false);
    Some(if full <= room {
        (full, false)
    } else {
        (long(true), true)
    })
}

pub fn dock(ui: &mut Ui, m: &Model, short: bool) {
    let mut x = 7.0;
    for tool in dock_tools(m) {
        let wide = tool_width(
            &|s, size, weight| ui.p.measure(s, size, weight),
            &tool,
            short,
        );
        let r = rect(x, 7.0, wide, DOCK_H - 14.0);
        let color = if tool.bad { ui.look.bad } else { ui.look.text };
        let icon = if short {
            r
        } else {
            rect(r.x + 12.0, r.y, 20.0, r.h)
        };
        ui.glyph(tool.icon, icon, 18.0, color);
        if !short {
            let words = rect(r.x + 39.0, r.y, r.w - 40.0, r.h);
            ui.text(&tool.label, words, 14.0, 400, color);
        }
        ui.hit(r, 11.0, Act::Do(tool.deed));
        x += wide + 2.0;
    }
}

pub fn width(card: &Card) -> f32 {
    match card {
        Card::Settings => settings::WIDTH,
        Card::Menu(_) => MENU_W,
        Card::Sure { .. } | Card::Taken { .. } => DIALOG_W,
    }
}

/// Returns how high all of it is.
pub fn paint(ui: &mut Ui, m: &Model, w: f32) -> f32 {
    match &m.card {
        Some(Card::Settings) => {
            let page = Page {
                manifest: manifest(),
                values: &m.values,
                config: &m.config,
                synced: m.synced,
                hub: m.hub.is_some(),
            };
            settings::paint(ui, &page, w, m.card_scroll, None)
        }
        Some(Card::Menu(list)) => menu(ui, list, w, m.card_scroll),
        Some(Card::Sure {
            title,
            words,
            button,
            act,
        }) => {
            let y = heading(ui, title, words, w);
            let cells = rect(20.0, y, w - 40.0, 42.0).columns(2, 10.0);
            ui.button(cells[0], t("Để lại"), Act::Dismiss);
            danger(ui, cells[1], button, act.clone());
            y + 62.0
        }
        Some(Card::Taken { names, folder }) => taken(ui, names, folder, w),
        None => 0.0,
    }
}

fn paragraph(ui: &Ui, words: &str, x: f32, y: f32, w: f32, size: f32, color: Color) -> f32 {
    let high = ui.p.height(words, size, 400, w).ceil();
    let style = TextStyle {
        size,
        weight: 400,
        align: Align::Left,
        color,
        wrap: true,
    };
    ui.p.text(words, rect(x, y, w, high + 2.0), style);
    high
}

fn heading(ui: &Ui, title: &str, words: &str, w: f32) -> f32 {
    ui.text(
        title,
        rect(20.0, 18.0, w - 40.0, 26.0),
        17.0,
        600,
        ui.look.text,
    );
    let high = paragraph(ui, words, 20.0, 50.0, w - 40.0, 14.0, ui.look.dim);
    50.0 + high + 18.0
}

fn danger(ui: &mut Ui, r: Rect, label: &str, act: Act) {
    ui.p.fill(r, 12.0, ui.look.bad);
    ui.center(label, r, 14.0, 600, ui.look.on_bad);
    ui.hit(r, 12.0, act);
}

fn taken(ui: &mut Ui, names: &[String], folder: &str, w: f32) -> f32 {
    let title = if names.len() == 1 {
        t("Đã có file trùng tên").to_string()
    } else {
        tf("{} file trùng tên", &[&names.len()])
    };
    let some: Vec<String> = names.iter().take(3).map(|n| format!("\"{n}\"")).collect();
    let more = if names.len() > 3 {
        tf(" và {} mục nữa", &[&(names.len() - 3)])
    } else {
        String::new()
    };
    let words = tf(
        "{}{} đã có sẵn trong {}. Chọn cách xử lý:",
        &[&some.join(", "), &more, &folder],
    );
    let mut y = heading(ui, &title, &words, w);
    let row = |y: f32| rect(20.0, y, w - 40.0, 42.0);
    action(ui, row(y), t("Giữ cả hai"), Act::Answer(Answer::KeepBoth));
    y += 52.0;
    let cells = row(y).columns(2, 10.0);
    ui.button(
        cells[0],
        t("Thay bằng file mới"),
        Act::Answer(Answer::Replace),
    );
    ui.button(cells[1], t("Bỏ qua file trùng"), Act::Answer(Answer::Skip));
    y += 52.0;
    ui.button(row(y), t("Dừng lại"), Act::Answer(Answer::Stop));
    y + 62.0
}

fn menu(ui: &mut Ui, list: &[Option<MenuItem>], w: f32, scroll: f32) -> f32 {
    let mut y = 7.0 - scroll;
    for item in list {
        let Some(item) = item else {
            ui.line(rect(14.0, y + 4.0, w - 28.0, 1.0));
            y += 9.0;
            continue;
        };
        let r = rect(7.0, y, w - 14.0, 36.0);
        let bad = matches!(
            item.act,
            Act::Do(Deed::Delete | Deed::Destroy | Deed::EmptyBin)
        );
        let color = if bad { ui.look.bad } else { ui.look.text };
        ui.glyph(item.icon, rect(r.x + 10.0, y, 20.0, 36.0), 17.0, color);
        let keys = ui.width(item.keys, 12.0, 400);
        let words = rect(r.x + 40.0, y, r.w - 56.0 - keys, 36.0);
        ui.text(&item.label, words, 14.0, 400, color);
        ui.right(item.keys, r.inset(10.0, 0.0), 12.0, 400, ui.look.faint);
        ui.hit(r, 10.0, item.act.clone());
        y += 37.0;
    }
    y + scroll + 7.0
}

pub fn jobs(ui: &mut Ui, m: &Model, w: f32) {
    for (i, job) in m.jobs.iter().enumerate() {
        let r = rect(0.0, i as f32 * JOB_H, w, JOB_H);
        if i > 0 {
            ui.line(rect(16.0, r.y, w - 32.0, 1.0));
        }
        one_job(ui, job, r);
    }
}

fn one_job(ui: &mut Ui, job: &Job, r: Rect) {
    let button = |n: f32| rect(r.right() - 12.0 - 32.0 * n, r.y + 10.0, 30.0, 30.0);
    let words = rect(r.x + 18.0, r.y + 12.0, r.w - 100.0, 22.0);
    let under = rect(words.x, r.y + 48.0, r.w - 36.0, 20.0);
    match &job.state {
        JobState::Running(progress) => {
            let paused = progress.paused.load(std::sync::atomic::Ordering::Relaxed);
            let title = if paused {
                t("Đang tạm dừng")
            } else {
                &job.title
            };
            ui.text(title, words, 14.0, 600, ui.look.text);
            let icon = if paused { icons::PLAY } else { icons::PAUSE };
            ui.glyph(icon, button(2.0), 15.0, ui.look.dim);
            ui.hit(button(2.0), 9.0, Act::JobPause(job.id));
            ui.glyph(icons::CLOSE, button(1.0), 14.0, ui.look.dim);
            ui.hit(button(1.0), 9.0, Act::JobStop(job.id));
            let part = progress.part();
            let track = rect(words.x, r.y + 42.0, r.w - 36.0, 5.0);
            ui.p.fill(track, 2.5, ui.look.line);
            let full = rect(
                track.x,
                track.y,
                track.w * part.unwrap_or(0.0).min(1.0),
                5.0,
            );
            ui.p.fill(full, 2.5, ui.look.accent);
            let (done, total) = progress.bytes.get();
            let spent = progress.since.elapsed().as_secs_f32();
            let mut end = String::new();
            if total > 0 {
                end = format!("{} / {}", size(done), size(total));
                if let Some(part) = part.filter(|part| *part > 0.02 && spent > 2.0 && !paused) {
                    end = format!("{end}, {}", left((spent / part * (1.0 - part)) as u64));
                }
            }
            let taken = ui.width(&end, 12.0, 400);
            let now = progress.now.lock().unwrap_or_else(PoisonError::into_inner);
            let name = rect(under.x, under.y + 3.0, under.w - taken - 10.0, under.h);
            ui.text(&now, name, 12.0, 400, ui.look.dim);
            ui.right(&end, under.offset(0.0, 3.0), 12.0, 400, ui.look.dim);
        }
        JobState::Done { undo } => {
            let line = rect(r.x + 18.0, r.y, r.w - 60.0, r.h);
            ui.glyph(
                icons::CHECK,
                rect(line.x, r.y, 20.0, r.h),
                19.0,
                ui.look.accent,
            );
            let words = rect(line.x + 32.0, r.y, r.w - 180.0, r.h);
            ui.text(&job.title, words, 14.0, 400, ui.look.text);
            if *undo {
                let b = rect(r.right() - 132.0, r.cy() - 17.0, 84.0, 34.0);
                ui.p.fill(b, 10.0, ui.look.fill);
                ui.center(t("Hoàn tác"), b, 13.0, 600, ui.look.accent);
                ui.hit(b, 10.0, Act::JobUndo(job.id));
            }
            let x = rect(r.right() - 42.0, r.cy() - 15.0, 30.0, 30.0);
            ui.glyph(icons::CLOSE, x, 13.0, ui.look.dim);
            ui.hit(x, 9.0, Act::JobClose(job.id));
        }
        JobState::Failed => {
            let words = rect(r.x + 18.0, r.y + 10.0, r.w - 70.0, r.h - 20.0);
            let high = paragraph_height(ui, &job.title, words.w).min(words.h);
            let y = r.cy() - high / 2.0;
            paragraph(ui, &job.title, words.x, y, words.w, 13.0, ui.look.bad);
            let x = rect(r.right() - 42.0, r.cy() - 15.0, 30.0, 30.0);
            ui.glyph(icons::CLOSE, x, 13.0, ui.look.dim);
            ui.hit(x, 9.0, Act::JobClose(job.id));
        }
    }
}

fn paragraph_height(ui: &Ui, words: &str, w: f32) -> f32 {
    ui.p.height(words, 13.0, 400, w)
}
