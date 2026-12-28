//! Everything that talks to Windows. The rest of the bar only sees plain values.
#[path = "apps.platform.rs"]
pub mod apps;
#[path = "audio.platform.rs"]
pub mod audio;
#[path = "brightness.platform.rs"]
pub mod brightness;
#[path = "cpu.platform.rs"]
pub mod cpu;
#[path = "keys.platform.rs"]
pub mod keys;
#[path = "machine.platform.rs"]
pub mod machine;
#[path = "notes.platform.rs"]
pub mod notes;
#[path = "overlay.platform.rs"]
pub mod overlay;
#[path = "power.platform.rs"]
pub mod power;
#[path = "process.platform.rs"]
pub mod process;
#[path = "stats.platform.rs"]
pub mod stats;
#[path = "taskbar.platform.rs"]
pub mod taskbar;
#[path = "tray.platform.rs"]
pub mod tray;
#[path = "weather.platform.rs"]
pub mod weather;
#[path = "windows.platform.rs"]
pub mod windows;

use ::windows::Win32::Foundation::HWND;

pub fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut std::ffi::c_void)
}

/// Text up to the first zero.
pub fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}
