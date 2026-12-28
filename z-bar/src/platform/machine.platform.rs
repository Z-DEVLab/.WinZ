//! What this computer is made of. Asked once; nothing here needs higher rights.
use super::text;
use crate::core::machine::{ram_slots, Details, DiskInfo, Machine, RamSlots};
use std::collections::HashMap;
use std::ffi::c_void;
use windows::core::{w, Owned, HSTRING, PCWSTR};
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetUnicastIpAddressTable, MIB_UNICASTIPADDRESS_ROW, MIB_UNICASTIPADDRESS_TABLE,
};
use windows::Win32::Networking::WinSock::AF_INET;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Ioctl::{
    PropertyStandardQuery, StorageDeviceProperty, StorageDeviceSeekPenaltyProperty,
    DEVICE_SEEK_PENALTY_DESCRIPTOR, DISK_GEOMETRY_EX, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX,
    IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_ID,
    STORAGE_PROPERTY_QUERY,
};
use windows::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows::Win32::System::Registry::{
    RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, GetSystemFirmwareTable, GetTickCount64, RelationAll,
    RelationCache, RelationProcessorCore, RelationProcessorPackage, RSMB,
    SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};
use windows::Win32::System::Threading::{IsProcessorFeaturePresent, PF_VIRT_FIRMWARE_ENABLED};
use windows::Win32::System::IO::DeviceIoControl;

const MOST_DISKS: u32 = 16;

pub fn read() -> Machine {
    let mut out = Machine {
        cpu: cpu_name(),
        base: f64::from(cpu_megahertz()) * 1e6,
        logical: super::stats::cores(),
        virtualization: virtualization(),
        ram: slots(),
        disks: (0..MOST_DISKS)
            .filter_map(|number| Some((number, disk(number)?)))
            .collect(),
        ..Machine::default()
    };
    topology(&mut out);
    out
}

const CPU_KEY: PCWSTR = w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0");

fn cpu_name() -> String {
    let mut buffer = [0u16; 256];
    let mut bytes = std::mem::size_of_val(&buffer) as u32;
    // SAFETY: the buffer is passed with its size in bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            CPU_KEY,
            w!("ProcessorNameString"),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if status.is_ok() {
        text(&buffer).trim().to_string()
    } else {
        String::new()
    }
}

fn cpu_megahertz() -> u32 {
    let mut value = 0u32;
    let mut bytes = 4;
    // SAFETY: four bytes for a number of four.
    unsafe {
        let _ = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            CPU_KEY,
            w!("~MHz"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut bytes),
        );
    }
    value
}

/// With a hypervisor running, Windows itself is a guest and only sees that one is there.
fn virtualization() -> bool {
    #[cfg(target_arch = "x86_64")]
    let guest = std::arch::x86_64::__cpuid(1).ecx & (1 << 31) != 0;
    #[cfg(not(target_arch = "x86_64"))]
    let guest = false;
    // SAFETY: only a number is passed.
    guest || unsafe { IsProcessorFeaturePresent(PF_VIRT_FIRMWARE_ENABLED) }.as_bool()
}

fn topology(out: &mut Machine) {
    let mut bytes = 0;
    // SAFETY: the first call only tells the size; entries are read inside what Windows has filled.
    unsafe {
        let _ = GetLogicalProcessorInformationEx(RelationAll, None, &mut bytes);
        let mut buffer = vec![0u64; bytes as usize / 8 + 1];
        let base = buffer.as_mut_ptr().cast::<u8>();
        if GetLogicalProcessorInformationEx(RelationAll, Some(base.cast()), &mut bytes).is_err() {
            return;
        }
        let mut at = 0;
        while at + 8 <= bytes as usize {
            let item = base
                .add(at)
                .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>();
            let long = (&raw const (*item).Size).read_unaligned() as usize;
            let kind = (&raw const (*item).Relationship).read_unaligned();
            if kind == RelationProcessorCore {
                out.cores += 1;
            } else if kind == RelationProcessorPackage {
                out.sockets += 1;
            } else if kind == RelationCache {
                let cache = &raw const (*item).Anonymous.Cache;
                let level = usize::from((&raw const (*cache).Level).read_unaligned());
                if (1..=3).contains(&level) {
                    let size = (&raw const (*cache).CacheSize).read_unaligned();
                    out.caches[level - 1] += u64::from(size);
                }
            }
            if long == 0 {
                break;
            }
            at += long;
        }
    }
}

fn slots() -> RamSlots {
    // The table of Windows has a head of eight bytes before the one of the firmware.
    const HEAD: usize = 8;
    // SAFETY: the first call only tells the size.
    let table = unsafe {
        let size = GetSystemFirmwareTable(RSMB, 0, None);
        let mut table = vec![0u8; size as usize];
        let n = GetSystemFirmwareTable(RSMB, 0, Some(&mut table));
        table.truncate(n as usize);
        table
    };
    ram_slots(table.get(HEAD..).unwrap_or_default())
}

fn disk(number: u32) -> Option<DiskInfo> {
    let path = HSTRING::from(format!(r"\\.\PhysicalDrive{number}"));
    // SAFETY: the handle is closed by `Owned`. Without access rights only questions are allowed.
    let disk = unsafe {
        Owned::new(
            CreateFileW(
                &path,
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
            .ok()?,
        )
    };
    let ask = |code: u32, question: Option<&STORAGE_PROPERTY_QUERY>, room: &mut [u64]| {
        let input = question.map(|q| std::ptr::from_ref(q).cast::<c_void>());
        let size = question.map_or(0, |_| std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32);
        let mut n = 0;
        // SAFETY: both buffers are passed with their sizes.
        unsafe {
            DeviceIoControl(
                *disk,
                code,
                input,
                size,
                Some(room.as_mut_ptr().cast()),
                (room.len() * 8) as u32,
                Some(&mut n),
                None,
            )
        }
        .ok()
        .map(|()| n as usize)
    };
    let property = |id: STORAGE_PROPERTY_ID| STORAGE_PROPERTY_QUERY {
        PropertyId: id,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };

    let mut out = DiskInfo::default();
    let mut room = [0u64; 128];
    if let Some(n) = ask(
        IOCTL_STORAGE_QUERY_PROPERTY,
        Some(&property(StorageDeviceProperty)),
        &mut room,
    ) {
        // SAFETY: the buffer is larger than the head and aligned for it.
        let head = unsafe { &*room.as_ptr().cast::<STORAGE_DEVICE_DESCRIPTOR>() };
        // SAFETY: only the bytes the driver has written.
        let bytes = unsafe { std::slice::from_raw_parts(room.as_ptr().cast::<u8>(), n) };
        let words = |at: u32| {
            let rest = bytes.get(at as usize..).filter(|_| at > 0)?;
            let end = rest.iter().position(|b| *b == 0).unwrap_or(rest.len());
            Some(String::from_utf8_lossy(&rest[..end]).trim().to_string())
        };
        out.model = words(head.ProductIdOffset).unwrap_or_default();
    }
    let mut room = [0u64; 128];
    if ask(IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, None, &mut room).is_some() {
        // SAFETY: the buffer is larger than the structure and aligned for it.
        out.size = unsafe { &*room.as_ptr().cast::<DISK_GEOMETRY_EX>() }
            .DiskSize
            .max(0) as u64;
    }
    let mut room = [0u64; 128];
    let turns = ask(
        IOCTL_STORAGE_QUERY_PROPERTY,
        Some(&property(StorageDeviceSeekPenaltyProperty)),
        &mut room,
    );
    if turns.is_some() {
        // SAFETY: see above.
        let answer = unsafe { &*room.as_ptr().cast::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() };
        out.solid = Some(!answer.IncursSeekPenalty);
    }
    Some(out)
}

/// The numbers that belong to the whole computer.
pub fn totals(out: &mut Details) {
    let mut info = PERFORMANCE_INFORMATION::default();
    let size = std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32;
    // SAFETY: the structure is passed with its size.
    unsafe {
        out.up = GetTickCount64() / 1000;
        if GetPerformanceInfo(&mut info, size).is_err() {
            return;
        }
    }
    let bytes = |pages: usize| pages as u64 * info.PageSize as u64;
    out.processes = info.ProcessCount;
    out.threads = info.ThreadCount;
    out.handles = info.HandleCount;
    out.committed = bytes(info.CommitTotal);
    out.commit_limit = bytes(info.CommitLimit);
    out.cached = bytes(info.SystemCache);
    out.paged = bytes(info.KernelPaged);
    out.non_paged = bytes(info.KernelNonpaged);
}

/// The IPv4 address of every network interface, by its index.
pub fn addresses() -> HashMap<u32, String> {
    let mut out = HashMap::new();
    // SAFETY: the table is freed after its rows have been read.
    unsafe {
        let mut table: *mut MIB_UNICASTIPADDRESS_TABLE = std::ptr::null_mut();
        if GetUnicastIpAddressTable(AF_INET, &mut table).is_err() || table.is_null() {
            return out;
        }
        let first = (&raw const (*table).Table).cast::<MIB_UNICASTIPADDRESS_ROW>();
        for row in std::slice::from_raw_parts(first, (*table).NumEntries as usize) {
            let b = row.Address.Ipv4.sin_addr.S_un.S_un_b;
            let address = format!("{}.{}.{}.{}", b.s_b1, b.s_b2, b.s_b3, b.s_b4);
            out.entry(row.InterfaceIndex).or_insert(address);
        }
        FreeMibTable(table.cast());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_this_computer() {
        let machine = read();
        assert!(!machine.cpu.is_empty() && machine.base > 5e8);
        assert!(machine.sockets >= 1 && machine.cores >= 1);
        assert!(machine.logical >= machine.cores);
        let mut details = Details::default();
        totals(&mut details);
        assert!(details.processes > 1 && details.threads > details.processes);
        assert!(details.committed > 0 && details.committed <= details.commit_limit);
    }
}
