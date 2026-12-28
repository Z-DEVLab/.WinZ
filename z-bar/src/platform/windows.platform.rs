//! The windows a taskbar shows.
use super::{hwnd, text};
use crate::core::apps::Win;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use windows::core::{Owned, BOOL, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Default)]
pub struct WinList {
    known: HashMap<isize, (Option<String>, String)>,
}

impl WinList {
    pub fn list(&mut self) -> Vec<Win> {
        let mut raw: Vec<isize> = Vec::new();
        // SAFETY: the callback only runs during this call, while `raw` is alive.
        unsafe {
            let _ = EnumWindows(Some(collect), LPARAM((&raw mut raw) as isize));
        }
        self.known.retain(|known, _| raw.contains(known));
        raw.into_iter()
            .filter_map(|id| {
                let title = title(id);
                if title.is_empty() {
                    return None;
                }
                let (app_id, exe) = self.known.entry(id).or_insert_with(|| describe(id)).clone();
                Some(Win {
                    hwnd: id,
                    title,
                    exe,
                    app_id,
                })
            })
            .collect()
    }
}

unsafe extern "system" fn collect(win: HWND, out: LPARAM) -> BOOL {
    let out = &mut *(out.0 as *mut Vec<isize>);
    if IsWindowVisible(win).as_bool() {
        let ex = GetWindowLongPtrW(win, GWL_EXSTYLE) as u32;
        let owned = GetWindow(win, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
        let app = ex & WS_EX_APPWINDOW.0 != 0;
        let hidden = ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0;
        if (app || (!hidden && !owned)) && !cloaked(win) {
            out.push(win.0 as isize);
        }
    }
    BOOL(1)
}

/// Windows of other virtual desktops and suspended store apps say they are visible, but are not.
unsafe fn cloaked(win: HWND) -> bool {
    let mut value = 0u32;
    DwmGetWindowAttribute(win, DWMWA_CLOAKED, (&raw mut value).cast(), 4).is_ok() && value != 0
}

pub fn title(id: isize) -> String {
    let mut buffer = [0u16; 256];
    // SAFETY: the buffer is passed with its length.
    let n = unsafe { GetWindowTextW(hwnd(id), &mut buffer) };
    String::from_utf16_lossy(&buffer[..n.max(0) as usize])
        .trim()
        .to_string()
}

/// The program a window belongs to; empty when Windows does not tell.
pub fn exe(id: isize) -> String {
    describe(id).1
}

fn describe(id: isize) -> (Option<String>, String) {
    // SAFETY: handles are closed by `Owned`, strings are read within their length.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd(id), Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .map(|handle| Owned::new(handle))
            .ok();
        let mut exe = String::new();
        let mut packaged = None;
        if let Some(process) = &process {
            let mut buffer = [0u16; 1024];
            let mut n = buffer.len() as u32;
            let to = PWSTR(buffer.as_mut_ptr());
            if QueryFullProcessImageNameW(**process, PROCESS_NAME_WIN32, to, &mut n).is_ok() {
                exe = String::from_utf16_lossy(&buffer[..n as usize]);
            }
            let mut buffer = [0u16; 256];
            let mut n = buffer.len() as u32;
            if GetApplicationUserModelId(**process, &mut n, Some(PWSTR(buffer.as_mut_ptr())))
                .is_ok()
            {
                packaged = Some(text(&buffer)).filter(|id| !id.is_empty());
            }
        }
        (window_app_id(id).or(packaged), exe)
    }
}

unsafe fn window_app_id(id: isize) -> Option<String> {
    let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd(id)).ok()?;
    let value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
    let raw =
        windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc(&value).ok()?;
    let out = raw.to_string().unwrap_or_default();
    CoTaskMemFree(Some(raw.0 as _));
    Some(out).filter(|id| !id.is_empty())
}

pub fn foreground() -> isize {
    // SAFETY: no arguments.
    unsafe { GetForegroundWindow().0 as isize }
}

pub fn minimized(id: isize) -> bool {
    // SAFETY: a stale handle only makes the call fail.
    unsafe { IsIconic(hwnd(id)) }.as_bool()
}

/// The same windows in the order they lie on the screen.
pub fn from_front(ids: &[isize]) -> Vec<isize> {
    unsafe extern "system" fn add(win: HWND, out: LPARAM) -> BOOL {
        (*(out.0 as *mut Vec<isize>)).push(win.0 as isize);
        BOOL(1)
    }
    let mut all: Vec<isize> = Vec::new();
    // SAFETY: the callback only runs during this call, while `all` is alive.
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM((&raw mut all) as isize));
    }
    all.retain(|id| ids.contains(id));
    all
}

pub fn activate(id: isize) {
    let win = hwnd(id);
    // SAFETY: a stale handle only makes these calls fail.
    unsafe {
        if IsIconic(win).as_bool() {
            let _ = ShowWindowAsync(win, SW_RESTORE);
        }
        if !SetForegroundWindow(win).as_bool() || IsIconic(win).as_bool() {
            // Also reaches programs with higher rights and brings back what is minimised.
            SwitchToThisWindow(win, true);
        }
    }
}

pub fn minimize(id: isize) {
    // SAFETY: see `activate`.
    unsafe {
        let _ = ShowWindowAsync(hwnd(id), SW_MINIMIZE);
    }
}

pub fn close(id: isize) {
    // SAFETY: the same message the close button sends; the app may still ask to save.
    unsafe {
        let _ = PostMessageW(
            Some(hwnd(id)),
            WM_SYSCOMMAND,
            WPARAM(SC_CLOSE as usize),
            LPARAM(0),
        );
    }
}

/// A game or film covers the whole screen.
pub fn fullscreen_app(own: &[isize]) -> bool {
    let id = foreground();
    if id == 0 || own.contains(&id) {
        return false;
    }
    let win = hwnd(id);
    // SAFETY: all structures are initialised with their sizes.
    unsafe {
        let mut class = [0u16; 64];
        GetClassNameW(win, &mut class);
        let class = text(&class);
        let shell = [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "XamlExplorerHostIslandWindow",
            "MultitaskingViewFrame",
            "ForegroundStaging",
            "Windows.UI.Core.CoreWindow",
        ];
        if shell.contains(&class.as_str()) || !IsWindowVisible(win).as_bool() {
            return false;
        }
        let style = GetWindowLongPtrW(win, GWL_STYLE) as u32;
        // Maximised windows are as big as the screen too, but they still have a frame.
        let framed = style & WS_CAPTION.0 == WS_CAPTION.0 || style & WS_THICKFRAME.0 != 0;
        if IsZoomed(win).as_bool() && framed {
            return false;
        }
        let mut r = RECT::default();
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let monitor = MonitorFromWindow(win, MONITOR_DEFAULTTONEAREST);
        if GetWindowRect(win, &mut r).is_err() || !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return false;
        }
        let m = info.rcMonitor;
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

/// A game has the screen for itself or has put the pointer away.
pub fn playing() -> bool {
    let mut cursor = CURSORINFO {
        cbSize: std::mem::size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure carries its size.
    unsafe {
        let game = SHQueryUserNotificationState();
        game.is_ok_and(|state| state == QUNS_RUNNING_D3D_FULL_SCREEN)
            || (GetCursorInfo(&mut cursor).is_ok() && cursor.flags.0 & CURSOR_SHOWING.0 == 0)
    }
}

static LISTENER: AtomicIsize = AtomicIsize::new(0);
static TOLD: AtomicBool = AtomicBool::new(false);

/// Tells a window of ours that the list of windows may have changed.
pub struct Changes {
    hooks: Vec<HWINEVENTHOOK>,
}

pub const WM_WINDOWS: u32 = WM_APP + 2;

impl Changes {
    pub fn listen(to: HWND) -> Self {
        LISTENER.store(to.0 as isize, Ordering::SeqCst);
        let ranges = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ];
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        // SAFETY: the callback is a plain function and runs on this thread's message loop.
        let hooks = ranges
            .into_iter()
            .map(|(from, to)| unsafe {
                SetWinEventHook(from, to, None, Some(on_event), 0, 0, flags)
            })
            .collect();
        Self { hooks }
    }

    /// The next change is told again.
    pub fn seen() {
        TOLD.store(false, Ordering::SeqCst);
    }
}

impl Drop for Changes {
    fn drop(&mut self) {
        LISTENER.store(0, Ordering::SeqCst);
        for hook in &self.hooks {
            // SAFETY: each hook was made by `listen` and is removed once.
            unsafe {
                let _ = UnhookWinEvent(*hook);
            }
        }
    }
}

unsafe extern "system" fn on_event(
    _: HWINEVENTHOOK,
    _: u32,
    win: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if object != OBJID_WINDOW.0 || child != 0 || win.is_invalid() {
        return;
    }
    if TOLD.swap(true, Ordering::SeqCst) {
        return;
    }
    let to = LISTENER.load(Ordering::SeqCst);
    if to != 0 {
        let _ = PostMessageW(Some(hwnd(to)), WM_WINDOWS, WPARAM(0), LPARAM(0));
    }
}
