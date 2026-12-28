//! The window: no frame of its own, but everything Windows can do with one, and its shadow.
use crate::core::saved::Window;
use smooth_compose::{Bitmap, Gfx, Layer};
use std::rc::Rc;
use windows::core::{w, Interface, Result, BOOL, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_NCRENDERING_POLICY,
    DWMWA_USE_HOSTBACKDROPBRUSH, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    DWMWINDOWATTRIBUTE,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromRect, MonitorFromWindow, ScreenToClient, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TME_NONCLIENT,
    TRACKMOUSEEVENT, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionNineGridBrush, CompositionTarget, SpriteVisual};
use windows_numerics::Vector2;

pub const CLASS: PCWSTR = w!("WinZ.ZFile");
const SHADE: PCWSTR = w!("WinZ.ZFile.Shadow");
const ICON: PCWSTR = PCWSTR(1 as _);

fn set<T>(win: HWND, what: DWMWINDOWATTRIBUTE, value: T) {
    // SAFETY: the pointer and the size belong to the same local value.
    unsafe {
        let _ = DwmSetWindowAttribute(
            win,
            what,
            (&raw const value).cast(),
            std::mem::size_of::<T>() as u32,
        );
    }
}

unsafe extern "system" fn pass(win: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(win, message, w, l)
}

fn instance() -> Result<HINSTANCE> {
    // SAFETY: asks for the module of this program.
    Ok(unsafe { GetModuleHandleW(None)? }.into())
}

/// Not shown yet.
pub fn create(on_message: WNDPROC) -> Result<HWND> {
    let instance = instance()?;
    // SAFETY: class names are constants and the window procedure lives as long as the program.
    unsafe {
        let class = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: on_message,
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: LoadIconW(Some(instance), ICON).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);
        let win = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW,
            CLASS,
            w!("Z File"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1360,
            828,
            None,
            None,
            Some(instance),
            None,
        )?;
        set(win, DWMWA_USE_HOSTBACKDROPBRUSH, BOOL(1));
        set(win, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND);
        set(win, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE);
        // Only now does Windows ask for the frame again, and gets the answer of `whole`.
        let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        SetWindowPos(win, None, 0, 0, 0, 0, flags)?;
        Ok(win)
    }
}

pub fn target(gfx: &Gfx, win: HWND) -> Result<DesktopWindowTarget> {
    // SAFETY: the window lives as long as the target; both belong to this thread.
    unsafe {
        gfx.compositor
            .cast::<ICompositorDesktopInterop>()?
            .CreateDesktopWindowTarget(win, false)
    }
}

pub fn scale(win: HWND) -> f32 {
    // SAFETY: only reads a number.
    unsafe { GetDpiForWindow(win) }.max(96) as f32 / 96.0
}

fn monitor(at: HMONITOR) -> MONITORINFO {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure carries its size.
    unsafe {
        let _ = GetMonitorInfoW(at, &mut info);
    }
    info
}

/// The part of the screen under the window that is free for windows.
pub fn work_area(win: HWND) -> RECT {
    // SAFETY: only asks where the window is.
    monitor(unsafe { MonitorFromWindow(win, MONITOR_DEFAULTTONEAREST) }).rcWork
}

/// The window's content goes up to its edge. Returns the room it gets.
pub fn whole(win: HWND, l: LPARAM) {
    // SAFETY: called for WM_NCCALCSIZE with wParam 1, where lParam points to these parameters.
    unsafe {
        if !IsZoomed(win).as_bool() {
            return;
        }
        let all = &mut *(l.0 as *mut NCCALCSIZE_PARAMS);
        let info = monitor(MonitorFromRect(&all.rgrc[0], MONITOR_DEFAULTTONEAREST));
        let mut room = info.rcWork;
        if room == info.rcMonitor {
            // A hidden taskbar needs one line to notice the pointer.
            room.bottom -= 1;
        }
        all.rgrc[0] = room;
    }
}

pub fn zoomed(win: HWND) -> bool {
    // SAFETY: only asks.
    unsafe { IsZoomed(win) }.as_bool()
}

/// Posted, because Windows answers with more messages at once.
pub fn command(win: HWND, what: u32) {
    // SAFETY: only numbers are passed.
    unsafe {
        let _ = PostMessageW(Some(win), WM_SYSCOMMAND, WPARAM(what as usize), LPARAM(0));
    }
}
pub fn post(win: HWND, message: u32) {
    // SAFETY: only numbers are passed.
    unsafe {
        let _ = PostMessageW(Some(win), message, WPARAM(0), LPARAM(0));
    }
}
pub fn timer(win: HWND, id: usize, every: Option<u32>) {
    // SAFETY: the window belongs to this thread.
    unsafe {
        match every {
            Some(ms) => {
                SetTimer(Some(win), id, ms, None);
            }
            None => {
                let _ = KillTimer(Some(win), id);
            }
        }
    }
}
pub fn capture(win: HWND, on: bool) {
    // SAFETY: the window belongs to this thread.
    unsafe {
        if on {
            SetCapture(win);
        } else {
            let _ = ReleaseCapture();
        }
    }
}
pub fn watch_leave(win: HWND, on_frame: bool) {
    let mut track = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: if on_frame {
            TME_LEAVE | TME_NONCLIENT
        } else {
            TME_LEAVE
        },
        hwndTrack: win,
        dwHoverTime: 0,
    };
    // SAFETY: the structure carries its size.
    unsafe {
        let _ = TrackMouseEvent(&mut track);
    }
}
pub const LEFT: u32 = WM_MOUSELEAVE;

pub fn held(key: VIRTUAL_KEY) -> bool {
    // SAFETY: only reads the state of a key.
    unsafe { GetKeyState(i32::from(key.0)) < 0 }
}
/// Lines per notch of the wheel.
pub fn wheel_lines() -> f32 {
    let mut lines = 3u32;
    // SAFETY: the pointer is to a local number of the expected size.
    unsafe {
        let to = Some((&raw mut lines).cast());
        let _ = SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, to, Default::default());
    }
    lines.clamp(1, 20) as f32
}
pub fn to_client(win: HWND, x: i32, y: i32) -> (i32, i32) {
    let mut p = POINT { x, y };
    // SAFETY: a valid pointer to a local structure.
    unsafe {
        let _ = ScreenToClient(win, &mut p);
    }
    (p.x, p.y)
}
pub fn title(win: HWND, text: &str) {
    // SAFETY: the text outlives the call.
    unsafe {
        let _ = SetWindowTextW(win, &windows::core::HSTRING::from(text));
    }
}
pub fn rect_of(win: HWND) -> RECT {
    let mut r = RECT::default();
    // SAFETY: a valid pointer to a local structure.
    unsafe {
        let _ = GetWindowRect(win, &mut r);
    }
    r
}

/// The shadow lies in a window of its own: ours ends where the glass ends.
pub struct Shadow {
    win: HWND,
    _target: DesktopWindowTarget,
    visual: SpriteVisual,
    brush: CompositionNineGridBrush,
    layer: Layer,
    made_for: f32,
    reach: f32,
}

/// Black pixels around a rounded box, with nothing where the box is.
fn pixels(n: u32, reach: f32, corner: f32) -> Vec<u8> {
    let half = n as f32 / 2.0;
    let edge = half - reach;
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let (px, py) = ((x as f32 + 0.5 - half).abs(), (y as f32 + 0.5 - half).abs());
            let (qx, qy) = (px - edge + corner, py - edge + corner);
            let away = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - corner;
            let soft = (1.0 - away / reach).clamp(0.0, 1.0).powi(3) * 0.34;
            let near = (1.0 - away / (reach * 0.25)).clamp(0.0, 1.0).powi(2) * 0.12;
            let alpha = (soft + near) * (away + 0.5).clamp(0.0, 1.0);
            out.extend_from_slice(&[0, 0, 0, (alpha * 255.0).round() as u8]);
        }
    }
    out
}

impl Shadow {
    pub fn new(gfx: &Rc<Gfx>) -> Result<Self> {
        let instance = instance()?;
        // SAFETY: as for the window itself.
        let win = unsafe {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(pass),
                hInstance: instance,
                lpszClassName: SHADE,
                ..Default::default()
            });
            let win = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT
                    | WS_EX_LAYERED,
                SHADE,
                w!(""),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance),
                None,
            )?;
            SetLayeredWindowAttributes(win, COLORREF(0), 255, LWA_ALPHA)?;
            win
        };
        set(win, DWMWA_NCRENDERING_POLICY, 1i32);
        let target = target(gfx, win)?;
        let visual = gfx.compositor.CreateSpriteVisual()?;
        let brush = gfx.compositor.CreateNineGridBrush()?;
        brush.SetIsCenterHollow(true)?;
        visual.SetBrush(&brush)?;
        target.cast::<CompositionTarget>()?.SetRoot(&visual)?;
        Ok(Self {
            win,
            _target: target,
            visual,
            brush,
            layer: gfx.layer()?,
            made_for: 0.0,
            reach: 0.0,
        })
    }

    fn make(&mut self, scale: f32, radius: f32) -> Result<()> {
        if self.made_for == scale && !self.layer.stale() {
            return Ok(());
        }
        self.reach = (26.0 * scale).round();
        let inset = self.reach + (radius * scale * 2.0).round();
        let n = inset as u32 * 2 + 2;
        let bitmap = Bitmap::new(n, n, pixels(n, self.reach, radius * scale));
        self.layer.paint(n as f32, n as f32, 1.0, |p| {
            p.image_fit(&bitmap, p.area(), 1.0);
        })?;
        self.layer.stretch()?;
        self.brush.SetInsets(inset)?;
        self.brush.SetSource(self.layer.brush())?;
        self.made_for = scale;
        Ok(())
    }

    /// Lies right behind the window, wherever that goes.
    pub fn follow(&mut self, win: HWND, radius: f32) {
        // SAFETY: both windows belong to this thread.
        unsafe {
            let seen = IsWindowVisible(win).as_bool() && !IsIconic(win).as_bool() && !zoomed(win);
            if !seen || self.make(scale(win), radius).is_err() {
                let _ = ShowWindow(self.win, SW_HIDE);
                return;
            }
            let (r, reach) = (rect_of(win), self.reach as i32);
            let (w, h) = (r.right - r.left + 2 * reach, r.bottom - r.top + 2 * reach);
            let _ = self.visual.SetSize(Vector2 {
                X: w as f32,
                Y: h as f32,
            });
            let down = reach / 6;
            let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER;
            let _ = SetWindowPos(
                self.win,
                Some(win),
                r.left - reach,
                r.top - reach + down,
                w,
                h,
                flags,
            );
        }
    }
}

impl Drop for Shadow {
    fn drop(&mut self) {
        // SAFETY: created by `new` on this thread.
        unsafe {
            let _ = DestroyWindow(self.win);
        }
    }
}

/// Where the window is when it is neither maximized nor minimized.
pub fn normal_place(win: HWND) -> Option<Window> {
    let mut place = WINDOWPLACEMENT {
        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure carries its size.
    unsafe { GetWindowPlacement(win, &mut place) }.ok()?;
    let r = place.rcNormalPosition;
    Some(Window {
        x: r.left,
        y: r.top,
        w: r.right - r.left,
        h: r.bottom - r.top,
        maximized: place.showCmd == SW_SHOWMAXIMIZED.0 as u32,
    })
}

/// Back to where it was, or into the middle of the screen. Windows moves it if that screen is gone.
pub fn first_place(win: HWND, saved: Option<Window>) {
    // SAFETY: the window belongs to this thread and the structure carries its size.
    unsafe {
        if let Some(saved) = saved {
            let place = WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                showCmd: SW_HIDE.0 as u32,
                rcNormalPosition: RECT {
                    left: saved.x,
                    top: saved.y,
                    right: saved.x + saved.w,
                    bottom: saved.y + saved.h,
                },
                ..Default::default()
            };
            if SetWindowPlacement(win, &place).is_ok() {
                return;
            }
        }
        let (scale, room) = (scale(win), work_area(win));
        let (wide, high) = (room.right - room.left, room.bottom - room.top);
        let w = ((1360.0 * scale) as i32).min(wide * 9 / 10);
        let h = ((828.0 * scale) as i32).min(high * 9 / 10);
        let (x, y) = (room.left + (wide - w) / 2, room.top + (high - h) / 2);
        let _ = SetWindowPos(win, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}
