//! Brightness of the main screen: over the cable for monitors, through the driver on laptops.
use windows::core::{w, Owned};
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness, PHYSICAL_MONITOR,
};
use windows::Win32::Foundation::{HANDLE, POINT};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;

const QUERY: u32 = 0x23_0498;
const SET: u32 = 0x23_049c;
const PLUGGED_AND_BATTERY: u8 = 3;

pub fn get() -> Option<f32> {
    monitor(|screen| range(screen).map(|(lo, now, hi)| (now - lo) as f32 / (hi - lo) as f32))
        .or_else(|| {
            let panel = panel()?;
            let mut out = [0u8; 3];
            let mut n = 0;
            // SAFETY: the driver writes three bytes into a buffer of three.
            unsafe {
                DeviceIoControl(
                    *panel,
                    QUERY,
                    None,
                    0,
                    Some(out.as_mut_ptr().cast()),
                    3,
                    Some(&mut n),
                    None,
                )
                .ok()?;
            }
            (n == 3).then(|| f32::from(out[if out[0] == 2 { 2 } else { 1 }]) / 100.0)
        })
}

pub fn set(value: f32) {
    let value = value.clamp(0.0, 1.0);
    let done = monitor(|screen| {
        let (lo, _, hi) = range(screen)?;
        let to = lo + (value * (hi - lo) as f32).round() as u32;
        // SAFETY: the handle is valid inside `monitor`.
        (unsafe { SetMonitorBrightness(screen, to) } != 0).then_some(())
    });
    if done.is_some() {
        return;
    }
    if let Some(panel) = panel() {
        let level = (value * 100.0).round() as u8;
        let input = [PLUGGED_AND_BATTERY, level, level];
        // SAFETY: the driver reads three bytes.
        unsafe {
            let _ = DeviceIoControl(
                *panel,
                SET,
                Some(input.as_ptr().cast()),
                3,
                None,
                0,
                Some(&mut 0),
                None,
            );
        }
    }
}

fn range(screen: HANDLE) -> Option<(u32, u32, u32)> {
    let (mut lo, mut now, mut hi) = (0, 0, 0);
    // SAFETY: three valid pointers to local numbers.
    let ok = unsafe { GetMonitorBrightness(screen, &mut lo, &mut now, &mut hi) };
    (ok != 0 && hi > lo && now >= lo).then_some((lo, now, hi))
}

fn monitor<T>(with: impl FnOnce(HANDLE) -> Option<T>) -> Option<T> {
    // SAFETY: the array has the length Windows asked for and is handed back before returning.
    unsafe {
        let main = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut n = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(main, &mut n).ok()?;
        let mut list = vec![PHYSICAL_MONITOR::default(); n as usize];
        GetPhysicalMonitorsFromHMONITOR(main, &mut list).ok()?;
        let first = list.first().map(|screen| screen.hPhysicalMonitor);
        let out = first.and_then(with);
        let _ = DestroyPhysicalMonitors(&list);
        out
    }
}

fn panel() -> Option<Owned<HANDLE>> {
    // SAFETY: the handle is closed by `Owned`.
    unsafe {
        CreateFileW(
            w!(r"\\.\LCD"),
            (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
        .ok()
        .map(|handle| Owned::new(handle))
    }
}
