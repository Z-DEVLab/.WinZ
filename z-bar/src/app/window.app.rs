//! The message loop.
use super::{App, ANIMATE, SCENE, TICK, TUCK, WINDOWS};
use crate::platform::keys::WM_WIN_KEY;
use crate::platform::overlay::{main_screen, Overlay};
use crate::platform::windows::WM_WINDOWS;
use crate::services::worker::WM_EVENT;
use crate::ui::kit::{Act, Panel};
use std::cell::RefCell;
use std::sync::OnceLock;
use std::time::Instant;
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;
use windows::Win32::UI::WindowsAndMessaging::*;
use winz_shared::{WinZError, WinZResult};

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn taskbar_created() -> u32 {
    static ID: OnceLock<u32> = OnceLock::new();
    // SAFETY: a constant string.
    *ID.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

pub fn run(try_mode: bool) -> WinZResult<()> {
    let trouble = |err: windows::core::Error| WinZError::Platform(err.to_string());
    // SAFETY: called once on the thread that owns all windows; the queue lives until the end.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        })
        .map_err(trouble)?;
        let screen = main_screen();
        let area = if try_mode { screen.work } else { screen.full };
        let overlay = Overlay::new(Some(on_message), area).map_err(trouble)?;
        let app = App::new(overlay, try_mode)?;
        APP.with(|slot| *slot.borrow_mut() = Some(app));
        with_app(|app| app.settle());

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        if let Some(mut app) = APP.with(|slot| slot.borrow_mut().take()) {
            app.give_back("");
        }
    }
    Ok(())
}

/// `None` while the app is busy with another message.
fn with_app<T>(what: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|slot| slot.try_borrow_mut().ok()?.as_mut().map(what))
}

unsafe extern "system" fn on_message(win: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_CLOSE => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        // Not lost while the app is busy: no further one comes until this one has been answered.
        WM_WINDOWS => {
            SetTimer(Some(win), WINDOWS, 50, None);
            return LRESULT(0);
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_ENDSESSION if w.0 != 0 => {
            with_app(|app| app.give_back(""));
            return LRESULT(0);
        }
        _ => {}
    }
    let done = with_app(|app| {
        let done = app.on(win, message, w, l);
        if done {
            app.settle();
        }
        done
    });
    if done == Some(true) {
        LRESULT(0)
    } else {
        DefWindowProcW(win, message, w, l)
    }
}

impl App {
    fn place_of(&self, l: LPARAM) -> (f32, f32) {
        let x = (l.0 & 0xffff) as u16 as i16;
        let y = ((l.0 >> 16) & 0xffff) as u16 as i16;
        (
            f32::from(x) / self.scene.scale,
            f32::from(y) / self.scene.scale,
        )
    }

    /// Returns true when the message has been dealt with.
    fn on(&mut self, win: HWND, message: u32, w: WPARAM, l: LPARAM) -> bool {
        let (x, y) = self.place_of(l);
        match message {
            WM_EVENT => self.take_events(),
            WM_TIMER => self.timer(w.0),
            WM_WIN_KEY => self.act(Act::Open(Panel::Start)),
            WM_MOUSEMOVE => self.pointer_moved(x, y),
            WM_MOUSELEAVE => self.pointer_left(),
            WM_LBUTTONDOWN => self.pointer_down(x, y),
            WM_LBUTTONUP => self.pointer_up(x, y),
            WM_RBUTTONUP => self.right_click(x, y),
            WM_CAPTURECHANGED => self.press_lost(),
            WM_MOUSEWHEEL => {
                let mut p = POINT {
                    x: i32::from((l.0 & 0xffff) as u16 as i16),
                    y: i32::from(((l.0 >> 16) & 0xffff) as u16 as i16),
                };
                // SAFETY: a valid pointer to a local structure.
                unsafe {
                    let _ = ScreenToClient(win, &mut p);
                }
                let notches = f32::from((w.0 >> 16) as u16 as i16) / WHEEL_DELTA as f32;
                let scale = self.scene.scale;
                self.wheel(p.x as f32 / scale, p.y as f32 / scale, notches);
            }
            WM_CHAR => {
                if let Some(c) = char::from_u32(w.0 as u32) {
                    self.typed(c);
                }
            }
            WM_KEYDOWN => return self.key(VIRTUAL_KEY(w.0 as u16)),
            WM_ACTIVATE => {
                if w.0 & 0xffff == WA_INACTIVE as usize {
                    self.close_panel(false);
                }
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => self.rebuild(),
            WM_SETTINGCHANGE => self.settings_of_windows_changed(),
            other if other == taskbar_created() => self.taskbar_is_new(),
            _ => return false,
        }
        true
    }

    fn timer(&mut self, id: usize) {
        match id {
            TICK => self.tick(),
            ANIMATE => self.animate(),
            SCENE => {
                if self.scene.tick(Instant::now()).unwrap_or(false) {
                    self.scene.gfx.trim();
                }
            }
            WINDOWS => {
                self.overlay.timer(WINDOWS, None);
                self.refresh_windows();
            }
            TUCK => self.maybe_tuck(),
            _ => {}
        }
    }

    fn settings_of_windows_changed(&mut self) {
        // Perhaps the taskbar has taken its room again.
        self.overlay.timer(WINDOWS, Some(250));
        let now = main_screen();
        let moved = now.full != self.screen.full
            || now.scale != self.screen.scale
            || (self.m.try_mode && now.work != self.screen.work);
        if moved {
            self.rebuild();
        } else {
            self.screen = now;
            self.dress();
            self.pills_stale = true;
        }
    }
}
