#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod core;
mod platform;
mod services;
mod ui;

use crate::core::place::Place;
use windows::core::w;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

fn main() -> std::process::ExitCode {
    let first = std::env::args().nth(1).and_then(|arg| Place::read(&arg));
    // SAFETY: called before any window exists; the mutex lives until the process ends.
    let alone = unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CreateMutexW(None, true, w!("Local\\WinZ.ZFile")).is_ok()
            && GetLastError() != ERROR_ALREADY_EXISTS
    };
    if !alone && app::hand_over(first.as_ref()) {
        return std::process::ExitCode::SUCCESS;
    }
    match app::run(first) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("z-file: {}", err.detail());
            std::process::ExitCode::FAILURE
        }
    }
}
