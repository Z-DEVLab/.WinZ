//! A second process that outlives a crash of the bar and gives the taskbar back.
use crate::core::safety::Keeper;
use crate::platform::taskbar::WindowsTaskbar;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use windows::core::{Owned, HSTRING};
use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, OpenEventW, OpenProcess, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
    INFINITE, PROCESS_SYNCHRONIZE,
};

const NO_WINDOW: u32 = 0x0800_0000;
const PATIENCE_MS: u32 = 4000;

pub fn keeper() -> Option<Keeper<WindowsTaskbar>> {
    Some(Keeper::new(WindowsTaskbar, record()?))
}

fn record() -> Option<PathBuf> {
    let store = winz_shared::ConfigStore::for_current_user().ok()?;
    Some(store.root_dir().join("z-bar").join("taskbar.json"))
}

pub struct Guard {
    alive: Arc<AtomicBool>,
}

impl Guard {
    /// Returns only after the guard has said that it is watching.
    pub fn start(on_end: impl FnOnce() + Send + 'static) -> Option<Self> {
        let own = std::process::id();
        let name = format!("Local\\WinZ.ZBar.Guard.{own}");
        // SAFETY: the handle is closed by `Owned`.
        let ready = unsafe {
            CreateEventW(None, true, false, &HSTRING::from(name.as_str()))
                .map(|handle| Owned::new(handle))
                .ok()?
        };
        let child = Command::new(std::env::current_exe().ok()?)
            .args(["--guard", &own.to_string(), &name])
            .creation_flags(NO_WINDOW)
            .spawn()
            .ok()?;
        // SAFETY: the event is open.
        if unsafe { WaitForSingleObject(*ready, PATIENCE_MS) } != WAIT_OBJECT_0 {
            return None;
        }
        let alive = Arc::new(AtomicBool::new(true));
        watch(child, alive.clone(), on_end)?;
        Some(Self { alive })
    }

    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }
}

fn watch(
    mut child: Child,
    alive: Arc<AtomicBool>,
    on_end: impl FnOnce() + Send + 'static,
) -> Option<()> {
    std::thread::Builder::new()
        .name("guard-watch".into())
        .spawn(move || {
            let _ = child.wait();
            alive.store(false, Ordering::SeqCst);
            on_end();
        })
        .ok()
        .map(|_| ())
}

/// What the second process does.
pub fn run(pid: u32, ready: &str) {
    // SAFETY: handles are closed by `Owned`.
    unsafe {
        let Ok(bar) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else {
            restore();
            return;
        };
        let bar: Owned<HANDLE> = Owned::new(bar);
        if let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, &HSTRING::from(ready)) {
            let event = Owned::new(event);
            let _ = SetEvent(*event);
        }
        WaitForSingleObject(*bar, INFINITE);
    }
    restore();
}

pub fn restore() {
    if let Some(keeper) = keeper() {
        keeper.restore();
    }
}
