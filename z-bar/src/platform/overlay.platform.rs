//! Two windows over the screen: one that is seen and lets every click through, and one that is
//! not seen and exists only where the pills are.
use smooth_shapes::Rect;
use windows::core::{w, Result, BOOL, PCWSTR};
use windows::Win32::Foundation::{
    COLORREF, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_EXCLUDED_FROM_PEEK, DWMWA_USE_HOSTBACKDROPBRUSH,
};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, DeleteObject, GetMonitorInfoW, MonitorFromPoint, SetWindowRgn,
    MONITORINFO, MONITOR_DEFAULTTOPRIMARY, RGN_OR,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::*;

pub use winz_glass::system::{animations, transparency};

pub const CLASS: PCWSTR = w!("WinZ.ZBar");
const SEEN: PCWSTR = w!("WinZ.ZBar.Glass");

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub full: RECT,
    pub work: RECT,
    pub scale: f32,
}

pub fn main_screen() -> Screen {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut dpi, mut dpi_y) = (96, 96);
    // SAFETY: the structure carries its size.
    unsafe {
        let main = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let _ = GetMonitorInfoW(main, &mut info);
        let _ = GetDpiForMonitor(main, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
    }
    Screen {
        full: info.rcMonitor,
        work: info.rcWork,
        scale: dpi as f32 / 96.0,
    }
}

unsafe extern "system" fn pass(win: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(win, message, w, l)
}

pub struct Overlay {
    pub glass: HWND,
    pub input: HWND,
}

impl Overlay {
    pub fn new(on_message: WNDPROC, at: RECT) -> Result<Self> {
        // SAFETY: class names are constants and the window procedure lives as long as the program.
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let plain = |class, handler| WNDCLASSW {
                lpfnWndProc: handler,
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: class,
                ..Default::default()
            };
            RegisterClassW(&plain(CLASS, on_message));
            RegisterClassW(&plain(SEEN, Some(pass)));
            let ex =
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let make = |class, more| {
                CreateWindowExW(
                    ex | more,
                    class,
                    w!("Z Bar"),
                    WS_POPUP,
                    at.left,
                    at.top,
                    at.right - at.left,
                    at.bottom - at.top,
                    None,
                    None,
                    Some(instance),
                    None,
                )
            };
            let glass = make(SEEN, WS_EX_TRANSPARENT | WS_EX_LAYERED)?;
            let input = make(CLASS, WINDOW_EX_STYLE::default())?;
            SetLayeredWindowAttributes(glass, COLORREF(0), 255, LWA_ALPHA)?;
            SetWindowRgn(input, Some(CreateRectRgn(0, 0, 0, 0)), false);
            for win in [glass, input] {
                let yes = BOOL(1);
                for what in [DWMWA_USE_HOSTBACKDROPBRUSH, DWMWA_EXCLUDED_FROM_PEEK] {
                    let _ = DwmSetWindowAttribute(win, what, (&raw const yes).cast(), 4);
                }
                // Without this Windows takes a window as big as the screen for a game.
                let _ = SetPropW(win, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
            }
            Ok(Self { glass, input })
        }
    }

    pub fn both(&self) -> [isize; 2] {
        [self.glass.0 as isize, self.input.0 as isize]
    }

    pub fn show(&self, on: bool) {
        for win in [self.glass, self.input] {
            // SAFETY: both windows belong to this thread.
            unsafe {
                let _ = ShowWindow(win, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }
    }

    pub fn place(&self, at: RECT) {
        for win in [self.glass, self.input] {
            // SAFETY: both windows belong to this thread.
            unsafe {
                let _ = SetWindowPos(
                    win,
                    Some(HWND_TOPMOST),
                    at.left,
                    at.top,
                    at.right - at.left,
                    at.bottom - at.top,
                    SWP_NOACTIVATE,
                );
            }
        }
    }

    /// Other windows that stay on top may have come later.
    pub fn stay_on_top(&self) {
        for win in [self.glass, self.input] {
            // SAFETY: both windows belong to this thread.
            unsafe {
                let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
                let _ = SetWindowPos(win, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            }
        }
    }

    /// Where the pointer is ours, in physical pixels.
    pub fn touchable(&self, areas: &[Rect]) {
        // SAFETY: Windows owns the final region; the others are deleted here.
        unsafe {
            let all = CreateRectRgn(0, 0, 0, 0);
            for a in areas {
                let one = CreateRectRgn(
                    a.x.floor() as i32,
                    a.y.floor() as i32,
                    a.right().ceil() as i32,
                    a.bottom().ceil() as i32,
                );
                CombineRgn(Some(all), Some(all), Some(one), RGN_OR);
                let _ = DeleteObject(one.into());
            }
            SetWindowRgn(self.input, Some(all), false);
        }
    }

    pub fn focused(&self) -> bool {
        // SAFETY: no arguments.
        unsafe { GetForegroundWindow() == self.input }
    }

    /// Take the keyboard. Windows only allows it to a program the user has just touched; after a
    /// key press it has to look as if the window in front handed it over.
    pub fn focus(&self) {
        // SAFETY: threads are detached again right after.
        unsafe {
            if SetForegroundWindow(self.input).as_bool() && self.focused() {
                return;
            }
            let other = GetWindowThreadProcessId(GetForegroundWindow(), None);
            let own = GetCurrentThreadId();
            if other != 0 && other != own && AttachThreadInput(other, own, true).as_bool() {
                let _ = SetForegroundWindow(self.input);
                let _ = AttachThreadInput(other, own, false);
            }
        }
    }

    /// Keep getting the pointer while a button is down, even outside.
    pub fn capture(&self, on: bool) {
        // SAFETY: the window belongs to this thread.
        unsafe {
            if on {
                SetCapture(self.input);
            } else {
                let _ = ReleaseCapture();
            }
        }
    }

    pub fn tell_when_pointer_leaves(&self) {
        let mut ask = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.input,
            dwHoverTime: 0,
        };
        // SAFETY: the structure carries its size.
        unsafe {
            let _ = TrackMouseEvent(&mut ask);
        }
    }

    pub fn timer(&self, id: usize, ms: Option<u32>) {
        // SAFETY: the window belongs to this thread.
        unsafe {
            match ms {
                Some(ms) => {
                    SetTimer(Some(self.input), id, ms, None);
                }
                None => {
                    let _ = KillTimer(Some(self.input), id);
                }
            }
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        for win in [self.input, self.glass] {
            // SAFETY: both windows belong to this thread.
            unsafe {
                let _ = DestroyWindow(win);
            }
        }
    }
}

pub fn pointer() -> (i32, i32) {
    let mut p = POINT::default();
    // SAFETY: a valid pointer to a local structure.
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}
