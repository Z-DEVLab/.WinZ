use super::process::Processes;
use super::{machine, text};
use crate::core::machine::{card_id, card_of, disk_name, engines, Details, Disk, Gpu, Net};
use super::cpu::Cpu;
use crate::core::usage::{gpu_load, group, share, Link, ProcRow, Sample};
use std::collections::HashMap;
use std::time::Instant;
use windows::core::{w, PCWSTR};
use windows::Wdk::Graphics::Direct3D::{
    D3DKMTCloseAdapter, D3DKMTOpenAdapterFromLuid, D3DKMTQueryAdapterInfo, D3DKMT_ADAPTER_PERFDATA,
    D3DKMT_CLOSEADAPTER, D3DKMT_OPENADAPTERFROMLUID, D3DKMT_QUERYADAPTERINFO,
    KMTQAITYPE_ADAPTERPERFDATA,
};
use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
};
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::System::Performance::*;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetActiveProcessorCount, ALL_PROCESSOR_GROUPS,
};

/// What is worth measuring right now. Nobody looks at the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Need {
    pub gpu: bool,
    pub details: bool,
}

pub fn cores() -> u32 {
    // SAFETY: no pointers are passed.
    unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) }.max(1)
}

#[derive(Default)]
pub struct Sampler {
    cpu: Cpu,
    net: Option<Instant>,
    /// What every connection has carried so far, by its number.
    carried: HashMap<u32, (u64, u64)>,
    counters: Option<Counters>,
    cards: Option<Vec<Card>>,
    gpu_by_process: HashMap<u32, f32>,
    processes: Processes,
}

struct Card {
    luid: LUID,
    id: String,
    name: String,
    ram: u64,
    shared: u64,
}

type Field = fn(&mut Disk) -> &mut f64;

impl Sampler {
    pub fn sample(&mut self, need: Need) -> Sample {
        let mut out = Sample {
            cpu: self.cpu.load(),
            ..Sample::default()
        };
        memory(&mut out);
        let mut details = Details::default();
        self.network(&mut out, need.details.then_some(&mut details.nets));
        if !need.gpu && !need.details {
            self.counters = None;
            self.gpu_by_process.clear();
            return out;
        }
        if self.counters.as_ref().is_none_or(|c| c.need != need) {
            self.counters = Counters::new(need);
        }
        let Some(counters) = &mut self.counters else {
            return out;
        };
        if !counters.collect() {
            return out;
        }
        if let Some((load, each)) = counters.gpu() {
            out.gpu = Some(load);
            self.gpu_by_process = each;
        }
        if need.details {
            machine::totals(&mut details);
            counters.disks(&mut details.disks);
            let sum = |of: fn(&Disk) -> f64| details.disks.iter().map(of).sum::<f64>();
            out.disk_read = sum(|disk| disk.read);
            out.disk_write = sum(|disk| disk.write);
            out.disk = details.disks.iter().map(|d| d.active).reduce(f32::max);
            out.clock = counters
                .value(counters.speed)
                .zip(counters.value(counters.clock))
                .map(|(percent, mega)| percent / 100.0 * mega * 1e6)
                .filter(|hertz| *hertz > 1e8);
            let cards = self.cards.get_or_insert_with(cards);
            counters.cards(cards, &mut details.gpus);
            if let Some(main) = details.gpus.iter().max_by_key(|gpu| gpu.vram.1) {
                out.gpu_temp = main.temp;
                out.vram = Some(main.vram);
            }
            out.details = Some(details);
        }
        out
    }

    pub fn processes(&mut self) -> Vec<ProcRow> {
        let list = self.processes.read(self.cpu.last(), &self.gpu_by_process);
        let mut names: HashMap<String, String> = HashMap::new();
        for proc in &list {
            if !names.contains_key(&proc.exe) {
                names.insert(proc.exe.clone(), self.processes.name(&proc.exe));
            }
        }
        group(list, |exe| names.get(exe).cloned().unwrap_or_default())
    }

    /// The cards of the computer count for the bar; the Task Manager lists the others as well.
    fn network(&mut self, out: &mut Sample, mut list: Option<&mut Vec<Net>>) {
        let now = Instant::now();
        let passed = self.net.replace(now);
        let passed = passed.map_or(1.0, |then| (now - then).as_secs_f64().max(0.05));
        let before = std::mem::take(&mut self.carried);
        let addresses = list.as_ref().map(|_| machine::addresses());
        let mut speed = 0u64;
        // SAFETY: the table is freed after its rows have been read.
        unsafe {
            let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
            if GetIfTable2(&mut table).is_err() || table.is_null() {
                return;
            }
            let n = (*table).NumEntries as usize;
            let rows = std::slice::from_raw_parts(
                (&raw const (*table).Table)
                    .cast::<windows::Win32::NetworkManagement::IpHelper::MIB_IF_ROW2>(),
                n,
            );
            for row in rows {
                let flags = row.InterfaceAndOperStatusFlags._bitfield;
                let (hardware, filter) = (flags & 1 != 0, flags & 2 != 0);
                if filter || row.OperStatus != IfOperStatusUp {
                    continue;
                }
                let link = match row.Type {
                    6 => Link::Cable,
                    71 => Link::Wifi,
                    _ => continue,
                };
                let index = row.InterfaceIndex;
                self.carried.insert(index, (row.InOctets, row.OutOctets));
                let old = before.get(&index).copied();
                let (in_old, out_old) = old.unwrap_or((row.InOctets, row.OutOctets));
                let down = row.InOctets.saturating_sub(in_old) as f64 / passed;
                let up = row.OutOctets.saturating_sub(out_old) as f64 / passed;
                if hardware {
                    out.down += down;
                    out.up += up;
                    speed = speed.max(row.ReceiveLinkSpeed);
                    if out.link != Link::Cable {
                        out.link = link;
                    }
                }
                let address = addresses.as_ref().and_then(|all| all.get(&index).cloned());
                // Windows keeps ends of tunnels that nobody uses; they have no address.
                if let Some(list) = list.as_mut().filter(|_| hardware || address.is_some()) {
                    list.push(Net {
                        name: text(&row.Alias),
                        adapter: text(&row.Description),
                        link,
                        down,
                        up,
                        speed: row.ReceiveLinkSpeed,
                        address,
                    });
                }
            }
            FreeMibTable(table.cast());
        }
        if let Some(list) = list {
            list.sort_by(|a, b| a.name.cmp(&b.name));
        }
        out.net = share(out.down.max(out.up) * 8.0, speed as f64);
    }
}

fn memory(out: &mut Sample) {
    let mut m = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure carries its size.
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
        out.ram_total = m.ullTotalPhys;
        out.ram_used = m.ullTotalPhys - m.ullAvailPhys;
        out.ram = share(out.ram_used as f64, out.ram_total as f64);
    }
}

fn cards() -> Vec<Card> {
    let list = || -> Option<Vec<Card>> {
        // SAFETY: plain COM calls without raw pointers.
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
            Some(
                (0..)
                    .map_while(|i| factory.EnumAdapters1(i).ok())
                    .filter_map(|adapter| adapter.GetDesc1().ok())
                    .filter(|d| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
                    .map(|d| Card {
                        luid: d.AdapterLuid,
                        id: card_id(d.AdapterLuid.HighPart, d.AdapterLuid.LowPart)
                            .to_ascii_uppercase(),
                        name: text(&d.Description),
                        ram: d.DedicatedVideoMemory as u64,
                        shared: d.SharedSystemMemory as u64,
                    })
                    .collect(),
            )
        }
    };
    list().unwrap_or_default()
}

fn temperature(id: LUID) -> Option<f32> {
    // SAFETY: the adapter is closed again; the query writes into a local structure of its size.
    unsafe {
        let mut open = D3DKMT_OPENADAPTERFROMLUID {
            AdapterLuid: id,
            ..Default::default()
        };
        if D3DKMTOpenAdapterFromLuid(&mut open).is_err() {
            return None;
        }
        let mut data = D3DKMT_ADAPTER_PERFDATA::default();
        let mut query = D3DKMT_QUERYADAPTERINFO {
            hAdapter: open.hAdapter,
            Type: KMTQAITYPE_ADAPTERPERFDATA,
            pPrivateDriverData: (&raw mut data).cast(),
            PrivateDriverDataSize: std::mem::size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32,
        };
        let ok = D3DKMTQueryAdapterInfo(&mut query).is_ok();
        let _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER {
            hAdapter: open.hAdapter,
        });
        let celsius = data.Temperature as f32 / 10.0;
        (ok && (5.0..130.0).contains(&celsius)).then_some(celsius)
    }
}

struct Counters {
    need: Need,
    query: PDH_HQUERY,
    engines: PDH_HCOUNTER,
    vram: PDH_HCOUNTER,
    shared: PDH_HCOUNTER,
    idle: PDH_HCOUNTER,
    read: PDH_HCOUNTER,
    write: PDH_HCOUNTER,
    wait: PDH_HCOUNTER,
    speed: PDH_HCOUNTER,
    clock: PDH_HCOUNTER,
    rounds: u32,
    buffer: Vec<u64>,
}

impl Counters {
    fn new(need: Need) -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        // SAFETY: the query is closed when the counters are dropped.
        if unsafe { PdhOpenQueryW(None, 0, &mut query) } != 0 {
            return None;
        }
        let add = |on: bool, path: PCWSTR| {
            let mut counter = PDH_HCOUNTER::default();
            if on {
                // SAFETY: a counter that could not be added stays null and is never read.
                unsafe { PdhAddEnglishCounterW(query, path, 0, &mut counter) };
            }
            counter
        };
        let d = need.details;
        Some(Self {
            need,
            engines: add(true, w!(r"\GPU Engine(*)\Utilization Percentage")),
            vram: add(d, w!(r"\GPU Adapter Memory(*)\Dedicated Usage")),
            shared: add(d, w!(r"\GPU Adapter Memory(*)\Shared Usage")),
            idle: add(d, w!(r"\PhysicalDisk(*)\% Idle Time")),
            read: add(d, w!(r"\PhysicalDisk(*)\Disk Read Bytes/sec")),
            write: add(d, w!(r"\PhysicalDisk(*)\Disk Write Bytes/sec")),
            wait: add(d, w!(r"\PhysicalDisk(*)\Avg. Disk sec/Transfer")),
            speed: add(
                d,
                w!(r"\Processor Information(_Total)\% Processor Performance"),
            ),
            clock: add(d, w!(r"\Processor Information(_Total)\Processor Frequency")),
            query,
            rounds: 0,
            buffer: Vec::new(),
        })
    }

    /// Most of these are differences, so the first round has no answer yet.
    fn collect(&mut self) -> bool {
        // SAFETY: the query is open.
        let ok = unsafe { PdhCollectQueryData(self.query) } == 0;
        self.rounds += 1;
        ok && self.rounds > 1
    }

    fn value(&self, counter: PDH_HCOUNTER) -> Option<f64> {
        if counter.is_invalid() {
            return None;
        }
        let mut value = PDH_FMT_COUNTERVALUE::default();
        // SAFETY: the counter belongs to the open query.
        unsafe {
            let status = PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, None, &mut value);
            (status == 0 && value.CStatus <= 1).then_some(value.Anonymous.doubleValue)
        }
    }

    fn list(&mut self, counter: PDH_HCOUNTER) -> Option<Vec<(String, f64)>> {
        if counter.is_invalid() {
            return None;
        }
        // SAFETY: names point into the same buffer, which outlives them here.
        unsafe {
            for _ in 0..3 {
                let mut bytes = (self.buffer.len() * 8) as u32;
                let mut n = 0;
                let to = self
                    .buffer
                    .as_mut_ptr()
                    .cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
                let status = PdhGetFormattedCounterArrayW(
                    counter,
                    PDH_FMT_DOUBLE,
                    &mut bytes,
                    &mut n,
                    (!self.buffer.is_empty()).then_some(to),
                );
                if status == 0 && !self.buffer.is_empty() {
                    let items = std::slice::from_raw_parts(to, n as usize);
                    return Some(
                        items
                            .iter()
                            .filter(|i| i.FmtValue.CStatus <= 1)
                            .map(|i| (i.FmtValue.Anonymous.doubleValue, i))
                            .map(|(value, i)| (i.szName.to_string().unwrap_or_default(), value))
                            .collect(),
                    );
                }
                if status != PDH_MORE_DATA && status != 0 {
                    return None;
                }
                self.buffer = vec![0; bytes as usize / 8 + 512];
            }
        }
        None
    }

    fn gpu(&mut self) -> Option<(f32, HashMap<u32, f32>)> {
        let items = self.list(self.engines)?;
        Some(gpu_load(
            items.iter().map(|(name, value)| (name.as_str(), *value)),
        ))
    }

    fn disks(&mut self, out: &mut Vec<Disk>) {
        for (name, idle) in self.list(self.idle).unwrap_or_default() {
            if let Some((number, letters)) = disk_name(&name) {
                out.push(Disk {
                    number,
                    letters,
                    active: (100.0 - idle).clamp(0.0, 100.0) as f32,
                    ..Disk::default()
                });
            }
        }
        out.sort_by_key(|disk| disk.number);
        let fields: [(PDH_HCOUNTER, Field); 3] = [
            (self.read, |disk| &mut disk.read),
            (self.write, |disk| &mut disk.write),
            (self.wait, |disk| &mut disk.wait),
        ];
        for (counter, field) in fields {
            for (name, value) in self.list(counter).unwrap_or_default() {
                let disk = disk_name(&name)
                    .and_then(|(number, _)| out.iter_mut().find(|disk| disk.number == number));
                if let Some(disk) = disk {
                    *field(disk) = value;
                }
            }
        }
        out.iter_mut().for_each(|disk| disk.wait *= 1000.0);
    }

    fn cards(&mut self, cards: &[Card], out: &mut Vec<Gpu>) {
        let items = self.list(self.engines).unwrap_or_default();
        let mut busy = engines(items.iter().map(|(name, value)| (name.as_str(), *value)));
        let (vram, shared) = (self.vram, self.shared);
        let mut used = |counter: PDH_HCOUNTER| {
            let mut sums: HashMap<String, u64> = HashMap::new();
            for (name, value) in self.list(counter).unwrap_or_default() {
                if let Some(card) = card_of(&name) {
                    *sums.entry(card.to_ascii_uppercase()).or_default() += value as u64;
                }
            }
            sums
        };
        let (vram, shared) = (used(vram), used(shared));
        for card in cards {
            let engines = busy.remove(&card.id).unwrap_or_default();
            let of = |sums: &HashMap<String, u64>| sums.get(&card.id).copied().unwrap_or(0);
            out.push(Gpu {
                id: card.id.clone(),
                name: card.name.clone(),
                load: engines.iter().map(|engine| engine.1).fold(0.0, f32::max),
                engines,
                vram: (of(&vram), card.ram),
                shared: (of(&shared), card.shared),
                temp: temperature(card.luid),
            });
        }
    }
}

impl Drop for Counters {
    fn drop(&mut self) {
        // SAFETY: the query was opened by `new` and is closed once.
        unsafe { PdhCloseQuery(self.query) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_this_computer() {
        let mut sampler = Sampler::default();
        let need = Need {
            gpu: true,
            details: true,
        };
        sampler.sample(need);
        std::thread::sleep(std::time::Duration::from_millis(400));
        let sample = sampler.sample(need);
        assert!((0.0..=100.0).contains(&sample.cpu));
        assert!(sample.ram > 0.0 && sample.ram_used < sample.ram_total);
        assert!(sample.gpu.is_none_or(|gpu| (0.0..=100.0).contains(&gpu)));
        println!("{sample:?}");
    }
}
