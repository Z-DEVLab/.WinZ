//! The parts of the computer that the Performance page of the Task Manager lists.
use super::usage::Link;
use std::collections::{BTreeMap, HashMap, VecDeque};

/// What does not change while the computer runs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Machine {
    pub cpu: String,
    /// In hertz.
    pub base: f64,
    pub sockets: u32,
    pub cores: u32,
    pub logical: u32,
    pub virtualization: bool,
    /// L1, L2 and L3 in bytes, all of a level together.
    pub caches: [u64; 3],
    pub ram: RamSlots,
    pub disks: HashMap<u32, DiskInfo>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RamSlots {
    /// In megatransfers per second; 0 when the computer does not say.
    pub speed: u32,
    pub used: u32,
    pub all: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DiskInfo {
    pub model: String,
    pub size: u64,
    /// `None` when the disk does not say whether it turns.
    pub solid: Option<bool>,
}

/// Measured every second while the Task Manager is open.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Details {
    pub processes: u32,
    pub threads: u32,
    pub handles: u32,
    /// Seconds since Windows was started.
    pub up: u64,
    pub committed: u64,
    pub commit_limit: u64,
    pub cached: u64,
    pub paged: u64,
    pub non_paged: u64,
    pub disks: Vec<Disk>,
    pub nets: Vec<Net>,
    pub gpus: Vec<Gpu>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Disk {
    pub number: u32,
    /// "C: D:"
    pub letters: String,
    pub active: f32,
    pub read: f64,
    pub write: f64,
    /// Milliseconds per request.
    pub wait: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Net {
    pub name: String,
    pub adapter: String,
    pub link: Link,
    pub down: f64,
    pub up: f64,
    /// Bits per second.
    pub speed: u64,
    pub address: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gpu {
    pub id: String,
    pub name: String,
    pub load: f32,
    /// Its busiest engine of each kind, as in ("3D", 12.0).
    pub engines: Vec<(String, f32)>,
    pub vram: (u64, u64),
    pub shared: (u64, u64),
    pub temp: Option<f32>,
}

pub fn disk_key(number: u32) -> String {
    format!("disk:{number}")
}
pub fn net_key(name: &str) -> String {
    format!("net:{name}")
}
pub fn gpu_key(id: &str) -> String {
    format!("gpu:{id}")
}

/// The last minute of every part, by its key. Some parts have a second line: `<key>/2`.
#[derive(Debug, Clone, Default)]
pub struct Lines {
    lines: HashMap<String, VecDeque<f32>>,
}

impl Lines {
    /// `seconds` have passed since the last call.
    pub fn push(&mut self, now: &Details, seconds: usize) {
        let mut add = |key: String, value: f32| {
            let line = self.lines.entry(key).or_default();
            for _ in 0..seconds.clamp(1, super::usage::SECONDS) {
                if line.len() == super::usage::SECONDS {
                    line.pop_front();
                }
                line.push_back(value);
            }
        };
        for disk in &now.disks {
            let key = disk_key(disk.number);
            add(format!("{key}/2"), (disk.read + disk.write) as f32);
            add(key, disk.active / 100.0);
        }
        for net in &now.nets {
            let key = net_key(&net.name);
            add(format!("{key}/2"), net.up as f32);
            add(key, net.down as f32);
        }
        for gpu in &now.gpus {
            let key = gpu_key(&gpu.id);
            let share = gpu.vram.0 as f32 / gpu.vram.1.max(1) as f32;
            add(format!("{key}/2"), share);
            add(key, gpu.load / 100.0);
        }
    }

    pub fn of(&self, key: &str) -> Vec<f32> {
        self.lines
            .get(key)
            .map(|line| line.iter().copied().collect())
            .unwrap_or_default()
    }

    /// What was not measured for a while has no last minute.
    pub fn clear(&mut self) {
        self.lines.clear();
    }
}

/// The top of a graph that has no natural end: the next round number of bytes per second.
pub fn ceiling(most: f32) -> f32 {
    let mut top = 100.0 * 1024.0;
    while top < most {
        top *= if (top / 1024.0).log10().fract().abs() < 0.01 {
            5.0
        } else {
            2.0
        };
    }
    top
}

/// "pid_1_luid_0x0_0xD3B5_phys_0_eng_3_engtype_Copy": which card, which engine, what kind.
fn engine(name: &str) -> Option<(&str, &str, &str)> {
    let rest = &name[name.find("luid_")? + 5..];
    let (card, rest) = rest.split_once("_phys_")?;
    let (number, kind) = rest.split_once("_engtype_")?;
    Some((card, number, kind))
}

/// The name Windows counts a card under, made from its two numbers.
pub fn card_id(high: i32, low: u32) -> String {
    format!("0x{high:08X}_0x{low:08X}")
}

pub fn card_of(name: &str) -> Option<&str> {
    let rest = &name[name.find("luid_")? + 5..];
    Some(rest.split_once("_phys_").map_or(rest, |(card, _)| card))
}

/// How busy every kind of engine of every card is.
pub fn engines<'a>(
    items: impl Iterator<Item = (&'a str, f64)>,
) -> HashMap<String, Vec<(String, f32)>> {
    let mut all: BTreeMap<(&str, &str, &str), f64> = BTreeMap::new();
    for (name, value) in items {
        if let Some(engine) = engine(name) {
            *all.entry(engine).or_default() += value;
        }
    }
    let mut out: HashMap<String, Vec<(String, f32)>> = HashMap::new();
    for ((card, _, kind), value) in all {
        let value = value.clamp(0.0, 100.0) as f32;
        let list = out.entry(card.to_ascii_uppercase()).or_default();
        match list.iter_mut().find(|(name, _)| name == kind) {
            Some((_, most)) => *most = most.max(value),
            None => list.push((kind.to_string(), value)),
        }
    }
    for list in out.values_mut() {
        list.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    }
    out
}

/// The memory modules out of the table the firmware keeps of the hardware.
pub fn ram_slots(table: &[u8]) -> RamSlots {
    const MODULE: u8 = 17;
    let word = |at: usize| -> Option<u32> {
        Some(u32::from(u16::from_le_bytes([
            *table.get(at)?,
            *table.get(at + 1)?,
        ])))
    };
    let mut out = RamSlots::default();
    let mut at = 0;
    while let (Some(&kind), Some(&long)) = (table.get(at), table.get(at + 1)) {
        let long = usize::from(long);
        if long < 4 {
            break;
        }
        if kind == MODULE && long > 0x16 {
            out.all += 1;
            if word(at + 0x0c).unwrap_or(0) != 0 {
                out.used += 1;
                let configured = if long > 0x21 { word(at + 0x20) } else { None };
                let speed = configured
                    .filter(|speed| *speed > 0 && *speed < 0xffff)
                    .or_else(|| word(at + 0x15))
                    .unwrap_or(0);
                out.speed = out.speed.max(speed);
            }
        }
        // Behind the fixed part come texts, closed by two zeros.
        let mut end = at + long;
        while end + 1 < table.len() && (table[end] != 0 || table[end + 1] != 0) {
            end += 1;
        }
        at = end + 2;
    }
    out
}

/// "1 C: D:" is disk 1 with two drives; "_Total" is none.
pub fn disk_name(name: &str) -> Option<(u32, String)> {
    let (number, letters) = name.split_once(' ').unwrap_or((name, ""));
    Some((number.parse().ok()?, letters.trim().to_string()))
}

/// "1:23:21:35", days first, the way Windows writes it.
pub fn uptime(seconds: u64) -> String {
    format!(
        "{}:{:02}:{:02}:{:02}",
        seconds / 86400,
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_card_has_its_own_engines() {
        let items = [
            (
                "pid_10_luid_0x00000000_0x0000d3b5_phys_0_eng_0_engtype_3D",
                30.0,
            ),
            (
                "pid_11_luid_0x00000000_0x0000D3B5_phys_0_eng_0_engtype_3D",
                5.0,
            ),
            (
                "pid_10_luid_0x00000000_0x0000d3b5_phys_0_eng_1_engtype_Copy",
                50.0,
            ),
            (
                "pid_10_luid_0x00000000_0x0000AAAA_phys_0_eng_0_engtype_3D",
                7.0,
            ),
            ("nonsense", 99.0),
        ];
        let all = engines(items.into_iter());
        assert_eq!(all.len(), 2);
        let first = &all[&card_id(0, 0xd3b5).to_ascii_uppercase()];
        assert_eq!(first[0], ("Copy".to_string(), 50.0));
        assert_eq!(first[1].0, "3D");
        assert_eq!(card_of("luid_0x0_0x1_phys_0"), Some("0x0_0x1"));
    }

    #[test]
    fn counts_memory_modules_and_empty_slots() {
        let module = |size: u16, speed: u16| {
            let mut raw = vec![0u8; 0x22];
            raw[0] = 17;
            raw[1] = 0x22;
            raw[0x0c..0x0e].copy_from_slice(&size.to_le_bytes());
            raw[0x15..0x17].copy_from_slice(&3600u16.to_le_bytes());
            raw[0x20..0x22].copy_from_slice(&speed.to_le_bytes());
            raw.extend(b"DIMM 1\0Maker\0\0");
            raw
        };
        let other = vec![1u8, 4, 0, 0, 0, 0];
        let table = [other, module(16384, 3200), module(0, 0), module(16384, 0)].concat();
        let slots = ram_slots(&table);
        assert_eq!((slots.used, slots.all, slots.speed), (2, 3, 3600));
        assert_eq!(ram_slots(&[17, 0, 1]), RamSlots::default(), "broken");
    }

    #[test]
    fn disks_are_known_by_number_and_letters() {
        assert_eq!(disk_name("1 C: D:"), Some((1, "C: D:".to_string())));
        assert_eq!(disk_name("3"), Some((3, String::new())));
        assert_eq!(disk_name("_Total"), None);
    }

    #[test]
    fn a_line_covers_one_minute_even_when_measured_less_often() {
        let mut lines = Lines::default();
        let now = Details {
            disks: vec![Disk {
                number: 1,
                active: 50.0,
                read: 10.0,
                write: 5.0,
                ..Disk::default()
            }],
            ..Details::default()
        };
        for _ in 0..45 {
            lines.push(&now, 2);
        }
        assert_eq!(lines.of("disk:1").len(), super::super::usage::SECONDS);
        assert_eq!(lines.of("disk:1")[0], 0.5);
        assert_eq!(lines.of("disk:1/2")[0], 15.0);
        assert!(lines.of("disk:2").is_empty());
    }

    #[test]
    fn a_graph_ends_at_a_round_number() {
        assert_eq!(ceiling(0.0), 100.0 * 1024.0);
        assert_eq!(ceiling(300.0 * 1024.0), 500.0 * 1024.0);
        assert_eq!(ceiling(900.0 * 1024.0), 1000.0 * 1024.0);
        assert!(ceiling(9e9) >= 9e9);
    }

    #[test]
    fn uptime_reads_like_in_windows() {
        assert_eq!(uptime(23 * 3600 + 21 * 60 + 35), "0:23:21:35");
        assert_eq!(uptime(2 * 86400 + 5), "2:00:00:05");
    }
}
