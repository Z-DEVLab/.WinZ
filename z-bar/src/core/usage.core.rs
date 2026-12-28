use super::apps::file_stem;
use super::bar::Metric;
use super::machine::Details;
use std::collections::{HashMap, VecDeque};

pub const SECONDS: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Link {
    #[default]
    None,
    Cable,
    Wifi,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sample {
    pub cpu: f32,
    pub ram: f32,
    pub ram_used: u64,
    pub ram_total: u64,
    pub gpu: Option<f32>,
    pub gpu_temp: Option<f32>,
    pub vram: Option<(u64, u64)>,
    /// Share of what the connection can carry.
    pub net: f32,
    pub down: f64,
    pub up: f64,
    pub link: Link,
    pub disk: Option<f32>,
    pub disk_read: f64,
    pub disk_write: f64,
    pub clock: Option<f64>,
    pub details: Option<Details>,
}

impl Sample {
    pub fn value(&self, metric: Metric) -> f32 {
        match metric {
            Metric::Cpu => self.cpu,
            Metric::Ram => self.ram,
            Metric::Gpu => self.gpu.unwrap_or(0.0),
            Metric::Net => self.net,
            Metric::Disk => self.disk.unwrap_or(0.0),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct History {
    values: [VecDeque<f32>; 5],
}

impl History {
    /// `seconds` have passed since the last call.
    pub fn push(&mut self, sample: &Sample, seconds: usize) {
        for metric in Metric::ALL {
            let list = &mut self.values[metric as usize];
            for _ in 0..seconds.clamp(1, SECONDS) {
                if list.len() == SECONDS {
                    list.pop_front();
                }
                list.push_back(sample.value(metric).clamp(0.0, 100.0) / 100.0);
            }
        }
    }

    /// The last minute or what is known of it, oldest first.
    pub fn of(&self, metric: Metric) -> Vec<f32> {
        self.values[metric as usize].iter().copied().collect()
    }
}

pub fn share(part: f64, whole: f64) -> f32 {
    if whole > 0.0 {
        ((part / whole) * 100.0).clamp(0.0, 100.0) as f32
    } else {
        0.0
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawProc {
    pub pid: u32,
    pub started: u64,
    pub exe: String,
    pub cpu: f32,
    pub ram: u64,
    pub gpu: f32,
    pub io: f64,
    pub threads: u32,
    pub handles: u32,
}

/// All processes of one app together.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProcRow {
    pub name: String,
    pub exe: String,
    pub cpu: f32,
    pub ram: u64,
    pub gpu: f32,
    pub io: f64,
    pub threads: u32,
    pub handles: u32,
    pub members: Vec<RawProc>,
    pub can_end: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Name,
    Cpu,
    Ram,
    Disk,
    Gpu,
    Threads,
    Handles,
}

/// How the list of processes is sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Order {
    pub by: Column,
    /// The smallest first.
    pub rising: bool,
}

impl Order {
    /// The way a column is wanted first: the heaviest on top, names from A.
    pub fn new(by: Column) -> Self {
        Self {
            by,
            rising: by == Column::Name,
        }
    }

    /// Another column starts anew; the same one turns around.
    pub fn click(self, by: Column) -> Self {
        if self.by == by {
            Self {
                rising: !self.rising,
                ..self
            }
        } else {
            Self::new(by)
        }
    }
}

impl ProcRow {
    fn by(&self, column: Column) -> f64 {
        match column {
            Column::Name => 0.0,
            Column::Cpu => f64::from(self.cpu),
            Column::Ram => self.ram as f64,
            Column::Gpu => f64::from(self.gpu),
            Column::Disk => self.io,
            Column::Threads => f64::from(self.threads),
            Column::Handles => f64::from(self.handles),
        }
    }
}

/// Splits how busy the processor is among those who worked on it.
pub fn shares(work: &[u64], busy: f32) -> Vec<f32> {
    let all: u64 = work.iter().sum();
    work.iter()
        .map(|own| *own as f32 / all.max(1) as f32 * busy)
        .collect()
}

/// "pid_12_luid_0x0_0xD3B5_phys_0_eng_3_engtype_Copy" is one engine of a card, used by one process.
fn engine(name: &str) -> Option<(u32, &str)> {
    let (pid, engine) = name.strip_prefix("pid_")?.split_once('_')?;
    Some((pid.parse().ok()?, engine))
}

/// How busy the graphics card is and who keeps it busy. A card is as busy as its busiest engine.
pub fn gpu_load<'a>(items: impl Iterator<Item = (&'a str, f64)>) -> (f32, HashMap<u32, f32>) {
    let mut engines: HashMap<&str, f64> = HashMap::new();
    let mut by_process: HashMap<u32, f32> = HashMap::new();
    for (name, value) in items.filter(|item| item.1 > 0.0) {
        if let Some((pid, engine)) = engine(name) {
            *engines.entry(engine).or_default() += value;
            let most = by_process.entry(pid).or_default();
            *most = most.max(value as f32);
        }
    }
    let busiest = engines.values().copied().fold(0.0, f64::max);
    (busiest.min(100.0) as f32, by_process)
}

/// Windows stops or signs the user out without some, and hides the path of those it protects.
pub fn can_end(exe: &str) -> bool {
    const NEEDED: [&str; 14] = [
        "csrss",
        "wininit",
        "winlogon",
        "services",
        "lsass",
        "lsaiso",
        "smss",
        "svchost",
        "dwm",
        "fontdrvhost",
        "system",
        "registry",
        "explorer",
        "z-bar",
    ];
    exe.contains('\\')
        && !NEEDED
            .iter()
            .any(|name| file_stem(exe).eq_ignore_ascii_case(name))
}

pub fn group(list: Vec<RawProc>, name_of: impl Fn(&str) -> String) -> Vec<ProcRow> {
    let mut rows: Vec<ProcRow> = Vec::new();
    for proc in list.into_iter().filter(|proc| !proc.exe.is_empty()) {
        let at = rows
            .iter()
            .position(|row| row.exe.eq_ignore_ascii_case(&proc.exe))
            .unwrap_or_else(|| {
                rows.push(ProcRow {
                    name: name_of(&proc.exe),
                    can_end: can_end(&proc.exe),
                    exe: proc.exe.clone(),
                    ..ProcRow::default()
                });
                rows.len() - 1
            });
        let row = &mut rows[at];
        row.cpu += proc.cpu;
        row.ram += proc.ram;
        row.gpu += proc.gpu;
        row.io += proc.io;
        row.threads += proc.threads;
        row.handles = row.handles.saturating_add(proc.handles);
        row.members.push(proc);
    }
    rows
}

/// Memory decides between equals, so idle apps do not trade places.
pub fn sort(rows: &mut [ProcRow], order: Order) {
    let name = |row: &ProcRow| winz_glass::text::fold(&row.name);
    rows.sort_by(|a, b| {
        let way = a.by(order.by).total_cmp(&b.by(order.by));
        let way = if order.by == Column::Name {
            name(a).cmp(&name(b))
        } else {
            way
        };
        let way = if order.rising { way } else { way.reverse() };
        way.then(b.ram.cmp(&a.ram)).then(a.name.cmp(&b.name))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_add_up_to_the_whole_load() {
        assert_eq!(shares(&[300, 0, 100], 12.0), [9.0, 0.0, 3.0]);
        assert_eq!(shares(&[0, 0], 12.0), [0.0, 0.0]);
        assert!(shares(&[], 12.0).is_empty());
    }

    fn raw(pid: u32, exe: &str, cpu: f32, ram: u64) -> RawProc {
        RawProc {
            pid,
            started: u64::from(pid) * 10,
            exe: exe.to_string(),
            cpu,
            ram,
            ..RawProc::default()
        }
    }

    #[test]
    fn history_is_a_minute_at_most() {
        let mut history = History::default();
        assert!(history.of(Metric::Cpu).is_empty());
        for i in 0..90 {
            history.push(
                &Sample {
                    cpu: i as f32,
                    ..Sample::default()
                },
                1,
            );
        }
        let cpu = history.of(Metric::Cpu);
        assert_eq!(cpu.len(), SECONDS);
        assert!((cpu[59] - 0.89).abs() < 1e-5 && (cpu[0] - 0.30).abs() < 1e-5);
    }

    #[test]
    fn processes_of_one_app_are_one_row() {
        let list = vec![
            raw(10, r"C:\Test\browser.exe", 3.0, 100),
            raw(11, r"C:\TEST\browser.exe", 2.0, 50),
            raw(12, r"C:\Test\editor.exe", 9.0, 10),
            raw(4, "", 1.0, 1),
        ];
        let mut rows = group(list, |exe| file_stem(exe).to_uppercase());
        sort(&mut rows, Order::new(Column::Cpu));
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "EDITOR");
        assert_eq!((rows[1].cpu, rows[1].ram), (5.0, 150));
        let pids: Vec<u32> = rows[1].members.iter().map(|one| one.pid).collect();
        assert_eq!(pids, [10, 11]);
        sort(&mut rows, Order::new(Column::Ram));
        assert_eq!(rows[0].name, "BROWSER");
    }

    #[test]
    fn a_second_click_on_a_column_turns_it_around() {
        let list = vec![
            raw(1, r"C:\Test\a.exe", 1.0, 30),
            raw(2, r"C:\Test\b.exe", 2.0, 20),
            raw(3, r"C:\Test\c.exe", 3.0, 10),
        ];
        let mut rows = group(list, |exe| file_stem(exe).to_string());
        let mut names = |order: Order| {
            sort(&mut rows, order);
            rows.iter().map(|row| row.name.clone()).collect::<String>()
        };
        let ram = Order::new(Column::Cpu).click(Column::Ram);
        assert_eq!(names(ram), "abc");
        assert_eq!(names(ram.click(Column::Ram)), "cba");
        assert_eq!(names(ram.click(Column::Name)), "abc");
        assert_eq!(names(ram.click(Column::Name).click(Column::Name)), "cba");
    }

    #[test]
    fn a_minute_stays_a_minute_when_measured_every_two_seconds() {
        let mut history = History::default();
        for _ in 0..30 {
            history.push(&Sample::default(), 2);
        }
        assert_eq!(history.of(Metric::Ram).len(), SECONDS);
    }

    #[test]
    fn what_windows_needs_cannot_be_ended() {
        for exe in [
            r"C:\Windows\System32\csrss.exe",
            r"C:\Windows\System32\SVCHOST.EXE",
            r"C:\Windows\explorer.exe",
            r"C:\Test\Z Bar\z-bar.exe",
            "Memory Compression",
            "",
        ] {
            assert!(!can_end(exe), "{exe}");
        }
        assert!(can_end(r"C:\Test\editor.exe"));
    }

    #[test]
    fn a_card_is_as_busy_as_its_busiest_engine() {
        let items = [
            ("pid_10_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 30.0),
            ("pid_11_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 25.0),
            ("pid_10_luid_0x0_0x1_phys_0_eng_4_engtype_VideoDecode", 40.0),
            ("nonsense", 99.0),
        ];
        let (all, each) = gpu_load(items.into_iter());
        assert!((all - 55.0).abs() < 0.01);
        assert_eq!((each[&10], each[&11]), (40.0, 25.0));
    }

    #[test]
    fn a_share_never_leaves_its_scale() {
        assert_eq!(share(5.0, 0.0), 0.0);
        assert_eq!(share(300.0, 100.0), 100.0);
        assert_eq!(share(25.0, 100.0), 25.0);
    }
}
