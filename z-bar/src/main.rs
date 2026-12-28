#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod core;
mod platform;
mod services;
mod ui;

use crate::services::guard;
use windows::core::w;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, LPARAM, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_CLOSE};

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--guard") => {
            if let (Some(Ok(pid)), Some(ready)) = (args.get(1).map(|pid| pid.parse()), args.get(2))
            {
                guard::run(pid, ready);
            }
            return std::process::ExitCode::SUCCESS;
        }
        Some("--restore") => {
            quit();
            guard::restore();
            return std::process::ExitCode::SUCCESS;
        }
        Some("--quit") => {
            quit();
            return std::process::ExitCode::SUCCESS;
        }
        _ => {}
    }
    let try_mode = args.iter().any(|arg| arg == "--try");
    // SAFETY: called before any window exists; the mutex lives until the process ends.
    let first = unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CreateMutexW(None, true, w!("Local\\WinZ.ZBar")).is_ok()
            && GetLastError() != ERROR_ALREADY_EXISTS
    };
    if !first {
        return std::process::ExitCode::SUCCESS;
    }
    // A crash without a guard may have left the taskbar hidden.
    if try_mode && guard::keeper().is_some_and(|keeper| keeper.hidden()) {
        guard::restore();
    }
    match app::run(try_mode) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            guard::restore();
            eprintln!("z-bar: {}", err.detail());
            std::process::ExitCode::FAILURE
        }
    }
}

/// Asks the running bar to end, the way it gives everything back.
fn quit() {
    // SAFETY: a constant class name and a message without pointers.
    unsafe {
        if let Ok(bar) = FindWindowW(platform::overlay::CLASS, None) {
            let _ = PostMessageW(Some(bar), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}
