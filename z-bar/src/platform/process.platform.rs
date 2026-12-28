use super::text;
use crate::core::apps::file_stem;
use crate::core::usage::{shares, RawProc};
use std::collections::HashMap;
use std::ffi::c_void;
use std::time::Instant;
use windows::core::{w, Owned, HSTRING, PWSTR};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};

windows::core::link!("ntdll.dll" "system" fn NtQuerySystemInformation(class: i32, out: *mut c_void, size: u32, needed: *mut u32) -> i32);

const PROCESSES: i32 = 5;
/// The program Windows itself runs in. Number 0 only stands for doing nothing.
const SYSTEM: u32 = 4;
const TOO_SMALL: i32 = 0xC000_0004_u32 as i32;

/// One entry of the list Windows keeps of its processes.
#[repr(C)]
struct Info {
    next: u32,
    threads: u32,
    private_ram: i64,
    faults: u32,
    peak_threads: u32,
    cycles: u64,
    started: i64,
    user: i64,
    kernel: i64,
    name_bytes: u16,
    name_room: u16,
    name: *const u16,
    priority: i32,
    pid: usize,
    parent: usize,
    handles: u32,
    session: u32,
    key: usize,
    sizes: [usize; 2],
    page_faults: u32,
    memory: [usize; 9],
    operations: [i64; 3],
    read: i64,
    written: i64,
    other: i64,
}

struct Seen {
    exe: String,
    cycles: u64,
    io: i64,
}

#[derive(Default)]
pub struct Processes {
    buffer: Vec<u64>,
    seen: HashMap<(u32, u64), Seen>,
    names: HashMap<String, String>,
    last: Option<Instant>,
}

impl Processes {
    /// All processes with what they used since the last call. Together they make up `busy`.
    pub fn read(&mut self, busy: f32, gpu: &HashMap<u32, f32>) -> Vec<RawProc> {
        if !self.fill() {
            return Vec::new();
        }
        let now = Instant::now();
        let passed = self.last.replace(now).map(|t| (now - t).as_secs_f64());
        let mut seen = std::mem::take(&mut self.seen);
        let (mut out, mut work) = (Vec::new(), Vec::new());
        let base = self.buffer.as_ptr().cast::<u8>();
        let mut at = 0usize;
        loop {
            // SAFETY: Windows filled the buffer with entries that point to the next one.
            let info = unsafe { &*base.add(at).cast::<Info>() };
            let (pid, started) = (info.pid as u32, info.started as u64);
            if pid >= SYSTEM {
                let before = seen.remove(&(pid, started));
                let (cycles, io) = (info.cycles, info.read + info.written);
                let (spent, rate) = match (&before, passed.filter(|s| *s > 0.05)) {
                    (Some(b), Some(s)) => (
                        cycles.saturating_sub(b.cycles),
                        (io - b.io).max(0) as f64 / s,
                    ),
                    _ => (0, 0.0),
                };
                let exe = before.map_or_else(|| path_of(pid, info), |b| b.exe);
                out.push(RawProc {
                    pid,
                    started,
                    exe: exe.clone(),
                    cpu: 0.0,
                    ram: info.private_ram.max(0) as u64,
                    gpu: gpu.get(&pid).copied().unwrap_or(0.0),
                    io: rate,
                    threads: info.threads,
                    handles: info.handles,
                });
                work.push(spent);
                self.seen.insert((pid, started), Seen { exe, cycles, io });
            }
            if info.next == 0 {
                break;
            }
            at += info.next as usize;
        }
        for (proc, cpu) in out.iter_mut().zip(shares(&work, busy)) {
            proc.cpu = cpu;
        }
        out
    }

    fn fill(&mut self) -> bool {
        for _ in 0..4 {
            let size = (self.buffer.len() * 8) as u32;
            let mut needed = 0;
            // SAFETY: the buffer is passed with its size in bytes.
            let status = unsafe {
                NtQuerySystemInformation(
                    PROCESSES,
                    self.buffer.as_mut_ptr().cast(),
                    size,
                    &mut needed,
                )
            };
            if status == 0 {
                return true;
            }
            if status != TOO_SMALL {
                return false;
            }
            self.buffer = vec![0; needed as usize / 8 + 8192];
        }
        false
    }

    /// The name an app gives itself.
    pub fn name(&mut self, exe: &str) -> String {
        self.names
            .entry(exe.to_string())
            .or_insert_with(|| description(exe).unwrap_or_else(|| file_stem(exe).to_string()))
            .clone()
    }
}

fn path_of(pid: u32, info: &Info) -> String {
    let mut buffer = [0u16; 1024];
    let mut n = buffer.len() as u32;
    // SAFETY: the handle is closed by `Owned`; the name lies in the buffer Windows filled.
    unsafe {
        if let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let process = Owned::new(process);
            let to = PWSTR(buffer.as_mut_ptr());
            if QueryFullProcessImageNameW(*process, PROCESS_NAME_WIN32, to, &mut n).is_ok() {
                return String::from_utf16_lossy(&buffer[..n as usize]);
            }
        }
        if info.name.is_null() {
            return String::new();
        }
        let name = std::slice::from_raw_parts(info.name, usize::from(info.name_bytes) / 2);
        String::from_utf16_lossy(name)
    }
}

fn description(exe: &str) -> Option<String> {
    let file = HSTRING::from(exe);
    // SAFETY: the block outlives every pointer into it.
    unsafe {
        let size = GetFileVersionInfoSizeW(&file, None);
        if size == 0 {
            return None;
        }
        let mut block = vec![0u8; size as usize];
        GetFileVersionInfoW(&file, None, size, block.as_mut_ptr().cast()).ok()?;
        let mut at = std::ptr::null_mut();
        let mut n = 0;
        let table = w!(r"\VarFileInfo\Translation");
        if !VerQueryValueW(block.as_ptr().cast(), table, &mut at, &mut n).as_bool() || n < 4 {
            return None;
        }
        let codes = std::slice::from_raw_parts(at.cast::<u16>(), 2);
        let key = format!(
            r"\StringFileInfo\{:04x}{:04x}\FileDescription",
            codes[0], codes[1]
        );
        let key = HSTRING::from(key);
        if !VerQueryValueW(block.as_ptr().cast(), &key, &mut at, &mut n).as_bool() || n == 0 {
            return None;
        }
        let name = text(std::slice::from_raw_parts(at.cast::<u16>(), n as usize));
        Some(name.trim().to_string()).filter(|name| !name.is_empty())
    }
}

/// Ends exactly the process that was shown; an id that has been reused is left alone.
pub fn end(pid: u32, started: u64) -> bool {
    // SAFETY: the handle is closed by `Owned`; all pointers are to local values.
    unsafe {
        let access = PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION;
        let Ok(process) = OpenProcess(access, false, pid) else {
            return false;
        };
        let process = Owned::new(process);
        let mut t = [FILETIME::default(); 4];
        let [a, b, c, d] = &mut t;
        if GetProcessTimes(*process, a, b, c, d).is_err() {
            return false;
        }
        let born = (u64::from(t[0].dwHighDateTime) << 32) | u64::from(t[0].dwLowDateTime);
        born == started && TerminateProcess(*process, 1).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_itself_with_its_real_start_time() {
        let mut list = Processes::default();
        let all = list.read(50.0, &HashMap::new());
        let own = all.iter().find(|p| p.pid == std::process::id());
        let own = own.expect("the test itself runs");
        assert!(own.exe.to_lowercase().ends_with(".exe"));
        assert!(own.ram > 100_000 && own.ram < 4 << 30, "{}", own.ram);
        assert!(
            !end(own.pid, own.started + 1),
            "another start time, another process"
        );
    }
}
