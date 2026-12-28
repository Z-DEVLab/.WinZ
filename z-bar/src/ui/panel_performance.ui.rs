//! The Performance page: every part of the computer with its last minute.
use super::kit::{Act, Ui};
use super::model::Model;
use super::panel_start::cut;
use crate::core::bar::Metric;
use crate::core::machine::{ceiling, disk_key, gpu_key, net_key, uptime, Details, Disk, Gpu, Net};
use crate::core::text::{bits, count, hertz, percent, rate, size};
use crate::core::usage::{Link, SECONDS};
use serde_json::json;
use smooth_shapes::{rect, Rect};
use winz_shared::{decimal, t, tf};

const SIDE: f32 = 252.0;
const ITEM: f32 = 64.0;

/// One entry of the list on the left.
pub struct Part {
    pub key: String,
    name: String,
    lines: [String; 2],
    /// Between 0 and 1.
    graph: Vec<f32>,
}

fn solid(m: &Model, disk: &Disk) -> &'static str {
    match m.machine.disks.get(&disk.number).and_then(|d| d.solid) {
        Some(true) => "SSD",
        Some(false) => "HDD",
        None => "",
    }
}

fn disk_title(disk: &Disk) -> String {
    let name = tf("Ổ {}", &[&disk.number]);
    if disk.letters.is_empty() {
        name
    } else {
        format!("{name} ({})", disk.letters)
    }
}

fn scaled(values: Vec<f32>, top: f32) -> Vec<f32> {
    values
        .into_iter()
        .map(|value| (value / top).min(1.0))
        .collect()
}

fn net_lines(m: &Model, net: &Net) -> (Vec<f32>, Vec<f32>, f32) {
    let key = net_key(&net.name);
    let (down, up) = (m.lines.of(&key), m.lines.of(&format!("{key}/2")));
    let top = ceiling(down.iter().chain(&up).copied().fold(0.0, f32::max));
    (scaled(down, top), scaled(up, top), top)
}

pub fn parts(m: &Model) -> Vec<Part> {
    let s = &m.sample;
    let none = Details::default();
    let d = s.details.as_ref().unwrap_or(&none);
    let clock = s.clock.map(hertz).unwrap_or_default();
    let mut out = vec![
        Part {
            key: "cpu".into(),
            name: "CPU".into(),
            lines: [format!("{:.0}%  {clock}", s.cpu), String::new()],
            graph: m.history.of(Metric::Cpu),
        },
        Part {
            key: "ram".into(),
            name: t("Bộ nhớ").into(),
            lines: [
                format!("{} / {}", size(s.ram_used), size(s.ram_total)),
                format!("{:.0}%", s.ram),
            ],
            graph: m.history.of(Metric::Ram),
        },
    ];
    for disk in &d.disks {
        out.push(Part {
            key: disk_key(disk.number),
            name: disk_title(disk),
            lines: [solid(m, disk).to_string(), format!("{:.0}%", disk.active)],
            graph: m.lines.of(&disk_key(disk.number)),
        });
    }
    for net in &d.nets {
        out.push(Part {
            key: net_key(&net.name),
            name: net.name.clone(),
            lines: [
                net.adapter.clone(),
                format!("↑ {}  ↓ {}", bits(net.up), bits(net.down)),
            ],
            graph: net_lines(m, net).0,
        });
    }
    for (i, gpu) in d.gpus.iter().enumerate() {
        let temp = gpu.temp.map(|temp| format!("  {temp:.0}°C"));
        out.push(Part {
            key: gpu_key(&gpu.id),
            name: format!("GPU {i}"),
            lines: [
                gpu.name.clone(),
                format!("{:.0}%{}", gpu.load, temp.unwrap_or_default()),
            ],
            graph: m.lines.of(&gpu_key(&gpu.id)),
        });
    }
    out
}

/// Where a click on a meter of the bar leads to.
pub fn part_of(m: &Model, metric: Metric) -> String {
    let details = m.sample.details.as_ref();
    let found = match metric {
        Metric::Cpu => None,
        Metric::Ram => Some("ram".to_string()),
        Metric::Disk => details.and_then(|d| Some(disk_key(d.disks.first()?.number))),
        Metric::Net => details.and_then(|d| {
            let most = |net: &&Net| (net.address.is_some(), (net.down + net.up) as u64);
            Some(net_key(&d.nets.iter().max_by_key(most)?.name))
        }),
        Metric::Gpu => details.and_then(|d| Some(gpu_key(&d.gpus.first()?.id))),
    };
    found.unwrap_or_else(|| "cpu".to_string())
}

pub fn paint(ui: &mut Ui, m: &Model, r: Rect) {
    let look = ui.look;
    ui.p.fill(rect(r.x, r.y, SIDE, r.h), 0.0, ui.look.well);
    ui.line(rect(r.x + SIDE, r.y, 1.0, r.h));
    let all = parts(m);
    let view = rect(r.x + 10.0, r.y + 8.0, SIDE - 20.0, r.h - 16.0);
    let shift = m.scroll_by(all.len() as f32 * ITEM - view.h);
    let chosen = all
        .iter()
        .find(|part| part.key == m.part)
        .or(all.first())
        .map_or("cpu", |part| part.key.as_str());
    ui.p.clip(view);
    for (i, part) in all.iter().enumerate() {
        let at = rect(view.x, view.y + i as f32 * ITEM - shift, view.w, ITEM - 4.0);
        if at.bottom() < view.y || at.y > view.bottom() {
            continue;
        }
        if part.key == chosen {
            ui.p.fill(at, 12.0, look.hover);
        }
        let small = rect(at.x + 8.0, at.cy() - 20.0, 62.0, 40.0);
        ui.p.fill(small, 6.0, look.fill);
        line(ui, small, &part.graph, 1.4, true, false);
        ui.p.stroke(small, 6.0, 1.0, look.line);
        let words = rect(
            small.right() + 10.0,
            at.y + 5.0,
            at.right() - small.right() - 14.0,
            18.0,
        );
        ui.p.clip(cut(rect(words.x, at.y, words.w, at.h), view));
        ui.text(&part.name, words, 13.0, 600, look.text);
        ui.text(&part.lines[0], words.offset(0.0, 17.0), 12.0, 400, look.dim);
        ui.text(&part.lines[1], words.offset(0.0, 33.0), 12.0, 400, look.dim);
        ui.p.unclip();
        let seen = cut(at, view);
        if seen.h > 8.0 {
            ui.hit(seen, 12.0, Act::Part(part.key.clone()));
        }
    }
    ui.p.unclip();

    let area = rect(r.x + SIDE + 20.0, r.y + 10.0, r.w - SIDE - 40.0, r.h - 22.0);
    let none = Details::default();
    let d = m.sample.details.as_ref().unwrap_or(&none);
    if chosen == "ram" {
        ram(ui, m, d, area);
    } else if let Some(one) = d.disks.iter().find(|x| disk_key(x.number) == chosen) {
        disk(ui, m, one, area);
    } else if let Some(one) = d.nets.iter().find(|x| net_key(&x.name) == chosen) {
        net(ui, m, one, area);
    } else if let Some(i) = d.gpus.iter().position(|x| gpu_key(&x.id) == chosen) {
        gpu(ui, m, i, &d.gpus[i], area);
    } else {
        cpu(ui, m, d, area);
    }
}

/// The newest value stands at the right edge.
fn line(ui: &mut Ui, r: Rect, values: &[f32], width: f32, fill: bool, second: bool) {
    let color = if second {
        ui.look.second
    } else {
        ui.look.accent
    };
    let known = r.w * values.len().saturating_sub(1) as f32 / (SECONDS - 1) as f32;
    ui.p.clip(r);
    let at = rect(r.right() - known, r.y + 1.5, known, r.h - 3.0);
    ui.p.chart(at, values, width, color, fill);
    ui.p.unclip();
}

fn head(ui: &Ui, r: Rect, name: &str, model: &str) {
    let look = ui.look;
    ui.text(name, rect(r.x, r.y, r.w * 0.5, 34.0), 22.0, 600, look.text);
    let left = r.x + ui.width(name, 22.0, 600) + 20.0;
    let rest = rect(left, r.y + 4.0, r.right() - left, 30.0);
    ui.right(model, rest, 14.0, 400, look.dim);
}

/// A graph with its name, its top value and the time below.
fn graph(ui: &mut Ui, r: Rect, name: &str, top: &str, lines: &[(&[f32], bool)]) {
    let look = ui.look;
    let words = rect(r.x, r.y, r.w, 18.0);
    ui.text(name, words, 12.0, 400, look.dim);
    ui.right(top, words, 12.0, 400, look.dim);
    let field = rect(r.x, r.y + 20.0, r.w, r.h - 38.0);
    ui.well(field, 8.0);
    let grid = look.line.alpha(look.line.a * 0.6);
    let rows = if field.h > 150.0 { 10 } else { 4 };
    for i in 1..rows {
        let y = (field.y + field.h * i as f32 / rows as f32).round();
        ui.p.fill(rect(field.x, y, field.w, 1.0), 0.0, grid);
    }
    for i in 1..12 {
        let x = (field.x + field.w * i as f32 / 12.0).round();
        ui.p.fill(rect(x, field.y, 1.0, field.h), 0.0, grid);
    }
    for (values, second) in lines {
        line(ui, field, values, 1.8, !second, *second);
    }
    ui.p.stroke(field, 8.0, 1.0, look.accent.alpha(0.5));
    let below = rect(r.x, field.bottom() + 1.0, r.w, 17.0);
    ui.text(t("60 giây"), below, 12.0, 400, look.faint);
    ui.right("0", below, 12.0, 400, look.faint);
}

/// Big numbers in rows, as many as fit beside each other.
fn big(ui: &Ui, r: Rect, rows: &[&[(&str, String)]]) {
    let look = ui.look;
    for (y, row) in rows.iter().enumerate() {
        let mut x = r.x;
        for (name, value) in *row {
            let wide = ui
                .width(name, 12.0, 400)
                .max(ui.width(value, 20.0, 600))
                .max(76.0);
            let at = rect(x, r.y + y as f32 * 52.0, wide + 6.0, 17.0);
            ui.text(name, at, 12.0, 400, look.dim);
            let below = rect(at.x, at.y + 17.0, at.w, 27.0);
            ui.text(value, below, 20.0, 600, look.text);
            x += wide + 22.0;
        }
    }
}

fn small(ui: &Ui, r: Rect, rows: &[(&str, String)]) {
    let look = ui.look;
    let names = rows
        .iter()
        .map(|(name, _)| ui.width(name, 13.0, 400))
        .fold(0.0, f32::max);
    let left = r.x + names + 18.0;
    for (i, (name, value)) in rows.iter().enumerate() {
        let y = r.y + i as f32 * 21.0;

        let at = rect(r.x, y, names + 4.0, 20.0);
        ui.text(name, at, 13.0, 400, look.dim);
        let at = rect(left, y, r.right() - left, 20.0);
        ui.text(value, at, 13.0, 600, look.text);
    }
}

fn on_bar(ui: &mut Ui, m: &Model, metric: Metric, r: Rect) {
    let look = ui.look;
    let y = r.bottom() - 13.0;
    let words = t("Hiện trên Z Bar");
    let wide = ui.width(words, 13.0, 400) + 4.0;
    ui.text(words, rect(r.x, y - 12.0, wide, 24.0), 13.0, 400, look.dim);
    let right = r.x + wide + 10.0 + 42.0;
    ui.switch(right, y, m.bar.usage.contains(&metric));
    let chosen: Vec<&str> = m.bar.usage.iter().map(|metric| metric.key()).collect();
    let next = super::panel_settings::toggled(&chosen, metric.key(), 1);
    let hit = rect(r.x - 6.0, y - 16.0, right - r.x + 10.0, 32.0);
    ui.hit(hit, 9.0, Act::Set("usage", json!(next)));
}

fn cpu(ui: &mut Ui, m: &Model, d: &Details, r: Rect) {
    let (s, c) = (&m.sample, &m.machine);
    head(ui, r, "CPU", &c.cpu);
    let field = rect(r.x, r.y + 40.0, r.w, 300.0);
    let values = m.history.of(Metric::Cpu);
    graph(ui, field, t("% sử dụng"), "100%", &[(&values, false)]);
    let below = rect(r.x, field.bottom() + 10.0, r.w, 0.0);
    let speed = s.clock.map_or("–".into(), hertz);
    big(
        ui,
        below,
        &[
            &[(t("Đang dùng"), percent(s.cpu)), (t("Tốc độ"), speed)],
            &[
                (t("Tiến trình"), count(d.processes.into())),
                (t("Luồng"), count(d.threads.into())),
                (t("Handle"), count(d.handles.into())),
            ],
            &[(t("Thời gian chạy"), uptime(d.up))],
        ],
    );
    let yes = if c.virtualization {
        t("Đã bật")
    } else {
        t("Đang tắt")
    };
    let cache = |i: usize| size_exact(c.caches[i]);
    small(
        ui,
        rect(r.x + r.w * 0.56, below.y, r.w * 0.44, 0.0),
        &[
            (t("Tốc độ gốc"), hertz(c.base)),
            (t("Socket"), c.sockets.to_string()),
            (t("Nhân"), c.cores.to_string()),
            (t("Luồng xử lý"), c.logical.to_string()),
            (t("Ảo hóa"), yes.to_string()),
            (t("Bộ đệm L1"), cache(0)),
            (t("Bộ đệm L2"), cache(1)),
            (t("Bộ đệm L3"), cache(2)),
        ],
    );
    on_bar(ui, m, Metric::Cpu, r);
}

fn size_exact(bytes: u64) -> String {
    let kilo = bytes as f64 / 1024.0;
    if kilo < 1000.0 {
        format!("{kilo:.0} KB")
    } else {
        format!("{} MB", decimal(kilo / 1024.0, 1))
    }
}

fn ram(ui: &mut Ui, m: &Model, d: &Details, r: Rect) {
    let look = ui.look;
    let (s, slots) = (&m.sample, &m.machine.ram);
    head(ui, r, t("Bộ nhớ"), &size(s.ram_total));
    let field = rect(r.x, r.y + 40.0, r.w, 236.0);
    let values = m.history.of(Metric::Ram);
    let top = size(s.ram_total);
    graph(ui, field, t("Đang dùng"), &top, &[(&values, false)]);

    let bar = rect(r.x, field.bottom() + 26.0, r.w, 30.0);
    let words = rect(r.x, field.bottom() + 5.0, r.w, 18.0);
    let free = s.ram_total.saturating_sub(s.ram_used + d.cached);
    let legend = format!(
        "{} {}   {} {}   {} {}",
        t("Đang dùng"),
        size(s.ram_used),
        t("Đệm"),
        size(d.cached),
        t("Trống"),
        size(free)
    );
    ui.text(t("Thành phần bộ nhớ"), words, 12.0, 400, look.dim);
    ui.right(&legend, words, 12.0, 400, look.dim);
    ui.p.fill(bar, 8.0, look.fill);
    let part = |bytes: u64| bar.w * (bytes as f64 / s.ram_total.max(1) as f64) as f32;
    let used = part(s.ram_used).min(bar.w);
    let cached = part(d.cached).min(bar.w - used);
    let both = rect(bar.x, bar.y, used + cached, bar.h);
    ui.p.fill(both, 8.0, look.accent.alpha(0.22));
    ui.p.fill(
        rect(bar.x, bar.y, used, bar.h),
        8.0,
        look.accent.alpha(0.62),
    );
    ui.p.stroke(bar, 8.0, 1.0, look.accent.alpha(0.5));

    let below = rect(r.x, bar.bottom() + 14.0, r.w, 0.0);
    let committed = format!("{} / {}", size(d.committed), size(d.commit_limit));
    big(
        ui,
        below,
        &[
            &[
                (t("Đang dùng"), size(s.ram_used)),
                (t("Còn lại"), size(s.ram_total.saturating_sub(s.ram_used))),
            ],
            &[(t("Đã cấp phát"), committed), (t("Đệm"), size(d.cached))],
            &[
                (t("Vùng phân trang"), size(d.paged)),
                (t("Vùng cố định"), size(d.non_paged)),
            ],
        ],
    );
    let mut facts = Vec::new();
    if slots.speed > 0 {
        facts.push((t("Tốc độ"), format!("{} MT/s", slots.speed)));
    }
    if slots.all > 0 {
        facts.push((t("Khe đã cắm"), format!("{} / {}", slots.used, slots.all)));
    }
    small(ui, rect(r.x + r.w * 0.62, below.y, r.w * 0.38, 0.0), &facts);
    on_bar(ui, m, Metric::Ram, r);
}

fn disk(ui: &mut Ui, m: &Model, one: &Disk, r: Rect) {
    let key = disk_key(one.number);
    let info = m.machine.disks.get(&one.number);
    head(
        ui,
        r,
        &disk_title(one),
        info.map_or("", |info| info.model.as_str()),
    );
    let field = rect(r.x, r.y + 40.0, r.w, 220.0);
    let values = m.lines.of(&key);
    graph(ui, field, t("Thời gian bận"), "100%", &[(&values, false)]);
    let moved = m.lines.of(&format!("{key}/2"));
    let top = ceiling(moved.iter().copied().fold(0.0, f32::max));
    let moved = scaled(moved, top);
    let second = rect(r.x, field.bottom() + 6.0, r.w, 128.0);
    let top = rate(top.into());
    graph(ui, second, t("Tốc độ đọc và ghi"), &top, &[(&moved, false)]);
    let below = rect(r.x, second.bottom() + 8.0, r.w, 0.0);
    let wait = format!("{} ms", decimal(one.wait, 1));
    big(
        ui,
        below,
        &[
            &[
                (t("Thời gian bận"), percent(one.active)),
                (t("Phản hồi trung bình"), wait),
            ],
            &[(t("Đọc"), rate(one.read)), (t("Ghi"), rate(one.write))],
        ],
    );
    let mut facts = Vec::new();
    if let Some(info) = info {
        facts.push((t("Dung lượng"), size(info.size)));
    }
    let kind = solid(m, one);
    if !kind.is_empty() {
        facts.push((t("Loại"), kind.to_string()));
    }
    small(ui, rect(r.x + r.w * 0.62, below.y, r.w * 0.38, 0.0), &facts);
}

fn net(ui: &mut Ui, m: &Model, one: &Net, r: Rect) {
    head(ui, r, &one.name, &one.adapter);
    let field = rect(r.x, r.y + 40.0, r.w, 330.0);
    let (down, up, top) = net_lines(m, one);
    let top = bits(top.into());
    graph(
        ui,
        field,
        t("Lưu lượng"),
        &top,
        &[(&down, false), (&up, true)],
    );
    let below = rect(r.x, field.bottom() + 10.0, r.w, 0.0);
    big(
        ui,
        below,
        &[
            &[(t("Tải về"), bits(one.down))],
            &[(t("Tải lên"), bits(one.up))],
        ],
    );
    let kind = if one.link == Link::Wifi {
        "Wi-Fi"
    } else {
        "Ethernet"
    };
    let mut facts = vec![(t("Kết nối"), kind.to_string())];
    if one.speed > 0 && one.speed < u64::MAX {
        facts.push((t("Tốc độ liên kết"), bits(one.speed as f64 / 8.0)));
    }
    if let Some(address) = &one.address {
        facts.push(("IPv4", address.clone()));
    }
    small(ui, rect(r.x + r.w * 0.5, below.y, r.w * 0.5, 0.0), &facts);
    on_bar(ui, m, Metric::Net, r);
}

fn gpu(ui: &mut Ui, m: &Model, i: usize, one: &Gpu, r: Rect) {
    let key = gpu_key(&one.id);
    head(ui, r, &format!("GPU {i}"), &one.name);
    let field = rect(r.x, r.y + 40.0, r.w, 220.0);
    let values = m.lines.of(&key);
    graph(ui, field, t("% sử dụng"), "100%", &[(&values, false)]);
    let second = rect(r.x, field.bottom() + 6.0, r.w, 128.0);
    let vram = m.lines.of(&format!("{key}/2"));
    let top = size(one.vram.1);
    graph(ui, second, t("Bộ nhớ riêng"), &top, &[(&vram, false)]);
    let below = rect(r.x, second.bottom() + 8.0, r.w, 0.0);
    let mut first = vec![(t("Đang dùng"), percent(one.load))];
    first.extend(one.temp.map(|temp| (t("Nhiệt độ"), format!("{temp:.0}°C"))));
    let of = |(used, all): (u64, u64)| format!("{} / {}", size(used), size(all));
    big(
        ui,
        below,
        &[
            &first,
            &[
                (t("Bộ nhớ riêng"), of(one.vram)),
                (t("Bộ nhớ chung"), of(one.shared)),
            ],
        ],
    );
    let engines: Vec<(&str, String)> = one
        .engines
        .iter()
        .take(5)
        .map(|(name, load)| (name.as_str(), percent(*load)))
        .collect();
    small(
        ui,
        rect(r.x + r.w * 0.68, below.y, r.w * 0.32, 0.0),
        &engines,
    );
    on_bar(ui, m, Metric::Gpu, r);
}
