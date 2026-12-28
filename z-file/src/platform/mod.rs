//! Everything that talks to Windows.
#[path = "clipboard.platform.rs"]
pub mod clipboard;
#[path = "drag.platform.rs"]
pub mod drag;
#[path = "folders.platform.rs"]
pub mod folders;
#[path = "recycle.platform.rs"]
pub mod recycle;
#[path = "shell.platform.rs"]
pub mod shell;
#[path = "window.platform.rs"]
pub mod window;

use windows::core::PWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::CoTaskMemFree;

pub fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut std::ffi::c_void)
}

fn take(text: PWSTR) -> String {
    // SAFETY: the shell hands over a zero-terminated string that the caller frees once.
    unsafe {
        let out = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0 as _));
        out
    }
}
