use super::overlay::main_screen;
use crate::core::safety::Taskbar;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::UI::Shell::{
    SHAppBarMessage, ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetPropW, GetWindowRect, IsWindowVisible, ShowWindow, SystemParametersInfoW,
    SPIF_SENDCHANGE, SPI_SETWORKAREA, SW_HIDE, SW_SHOWNA,
};

/// Not the window of our own tray, which goes by the same name.
pub fn of_explorer() -> Option<HWND> {
    let mark = HSTRING::from(winz_shared::TRAY_MARK);
    let mut last = None;
    // SAFETY: a constant class name and handles that were just found.
    unsafe {
        while let Ok(win) = FindWindowExW(None, last, w!("Shell_TrayWnd"), None) {
            if GetPropW(win, &mark).is_invalid() {
                return Some(win);
            }
            last = Some(win);
        }
    }
    None
}

/// The taskbar of the main screen.
pub struct WindowsTaskbar;

impl WindowsTaskbar {
    fn window() -> Option<HWND> {
        of_explorer()
    }
}

fn ask(message: u32, state: &mut APPBARDATA) -> usize {
    // SAFETY: the structure carries its size.
    unsafe { SHAppBarMessage(message, state) }
}

fn data(win: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: win,
        ..Default::default()
    }
}

impl Taskbar for WindowsTaskbar {
    fn auto_hides(&self) -> bool {
        let state = ask(ABM_GETSTATE, &mut data(HWND::default()));
        state as u32 & ABS_AUTOHIDE != 0
    }

    fn set_auto_hide(&self, on: bool) {
        let Some(win) = Self::window() else { return };
        let mut state = data(win);
        state.lParam = LPARAM(if on { ABS_AUTOHIDE as isize } else { 0 });
        ask(ABM_SETSTATE, &mut state);
    }

    fn visible(&self) -> bool {
        // SAFETY: the handle was just found.
        Self::window().is_some_and(|win| unsafe { IsWindowVisible(win) }.as_bool())
    }

    fn show(&self, on: bool) {
        if let Some(win) = Self::window() {
            // SAFETY: the handle was just found.
            unsafe {
                let _ = ShowWindow(win, if on { SW_SHOWNA } else { SW_HIDE });
            }
        }
    }

    fn takes_room(&self) -> bool {
        let Some(win) = Self::window() else {
            return false;
        };
        let mut bar = RECT::default();
        // SAFETY: a valid pointer to a local structure.
        if unsafe { GetWindowRect(win, &mut bar) }.is_err() {
            return false;
        }
        let screen = main_screen();
        room_of(bar, screen.full, screen.work)
    }

    /// When the taskbar comes back it takes its room again by itself.
    fn give_room(&self) {
        // All windows are told, and one that hangs must not hold up the bar.
        std::thread::spawn(|| {
            let mut full = main_screen().full;
            // SAFETY: a valid pointer to a local structure.
            unsafe {
                let to = Some((&raw mut full).cast());
                let _ = SystemParametersInfoW(SPI_SETWORKAREA, 0, to, SPIF_SENDCHANGE);
            }
        });
    }
}

/// The strip that is kept free is the one of the taskbar, not of another program at an edge.
fn room_of(bar: RECT, full: RECT, work: RECT) -> bool {
    let thick = (bar.right - bar.left).min(bar.bottom - bar.top);
    let kept = [
        work.left - full.left,
        work.top - full.top,
        full.right - work.right,
        full.bottom - work.bottom,
    ];
    let mut kept = kept.into_iter().filter(|room| *room != 0);
    thick > 0 && kept.next() == Some(thick) && kept.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_strip_of_the_taskbar_is_taken_back() {
        let r = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let full = r(0, 0, 2560, 1440);
        let bar = r(0, 1438, 2560, 1486);
        assert!(room_of(bar, full, r(0, 0, 2560, 1392)));
        assert!(!room_of(bar, full, full));
        assert!(!room_of(bar, full, r(300, 0, 2560, 1440)), "a side bar");
        assert!(!room_of(bar, full, r(300, 0, 2560, 1392)), "both");
    }
}
