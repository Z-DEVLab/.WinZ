//! The message loop.
use super::{remembered, win, App, Later, FLOATS};
use crate::core::geometry::{RADIUS, SMALLEST, TITLE};
use crate::core::place::Place;
use crate::core::saved::Saved;
use crate::core::settings::APP_ID;
use crate::platform::drag::Pull;
use crate::platform::{drag, shell};
use crate::services::events::WM_EVENT;
use crate::ui::model::Act;
use crate::ui::scene::{Part, Spot};
use smooth_compose::Gfx;
use std::cell::RefCell;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::DataExchange::{AddClipboardFormatListener, COPYDATASTRUCT};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;
use windows::Win32::UI::WindowsAndMessaging::*;
use winz_shared::{t, ConfigStore, WinZError, WinZResult};

pub const WM_LATER: u32 = WM_APP + 2;
/// Marks our own text among messages of other programs.
const HANDED: usize = 0x5A46;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static SHADOW: RefCell<Option<win::Shadow>> = const { RefCell::new(None) };
}

fn trouble(err: windows::core::Error) -> WinZError {
    WinZError::Platform(err.to_string())
}

pub fn run(first: Option<Place>) -> WinZResult<()> {
    // SAFETY: called once on the thread that owns all windows; the queue lives until the end.
    unsafe {
        OleInitialize(None).map_err(trouble)?;
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        })
        .map_err(trouble)?;
        let store = ConfigStore::for_current_user()?;
        let saved = Saved::load(&store.root_dir().join(APP_ID).join("state.json"));
        let window = win::create(Some(on_message)).map_err(trouble)?;
        win::first_place(window, remembered(&saved));
        let app = App::new(window, first)?;
        let gfx = app.scene.gfx.clone();
        APP.with(|slot| *slot.borrow_mut() = Some(app));
        shadow(&gfx);
        let zoomed = remembered(&saved).is_some_and(|w| w.maximized);
        let _ = ShowWindow(window, if zoomed { SW_SHOWMAXIMIZED } else { SW_SHOW });
        let r = win::rect_of(window);
        if !zoomed {
            on_app(|app| app.resized(r.right - r.left, r.bottom - r.top));
        }
        follow(window);
        let _ = SetForegroundWindow(window);
        let _ = AddClipboardFormatListener(window);
        let _ = drag::accept(window, |pull| {
            with_app(|app| {
                let answer = app.pulled(pull);
                app.settle();
                answer
            })
            .flatten()
        });

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        SHADOW.with(|slot| slot.borrow_mut().take());
        APP.with(|slot| slot.borrow_mut().take());
        OleUninitialize();
    }
    Ok(())
}

fn shadow(gfx: &std::rc::Rc<Gfx>) {
    let made = win::Shadow::new(gfx).ok();
    SHADOW.with(|slot| *slot.borrow_mut() = made);
}

fn follow(window: HWND) {
    SHADOW.with(|slot| {
        if let Ok(mut slot) = slot.try_borrow_mut() {
            if let Some(shadow) = slot.as_mut() {
                shadow.follow(window, RADIUS);
            }
        }
    });
}

/// `None` while the app is busy with another message.
fn with_app<T>(what: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|slot| slot.try_borrow_mut().ok()?.as_mut().map(what))
}

fn on_app(what: impl FnOnce(&mut App)) {
    with_app(|app| {
        what(app);
        app.settle();
    });
}

/// Gives what was asked for to the window that is already open. False when there is none.
pub fn hand_over(place: Option<&Place>) -> bool {
    let text: Vec<u16> = place
        .map(Place::text)
        .unwrap_or_default()
        .encode_utf16()
        .collect();
    let data = COPYDATASTRUCT {
        dwData: HANDED,
        cbData: (text.len() * 2) as u32,
        lpData: text.as_ptr() as *mut _,
    };
    // SAFETY: the text outlives the call, which waits for the other window.
    unsafe {
        let Ok(other) = FindWindowW(win::CLASS, None) else {
            return false;
        };
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let done = SendMessageTimeoutW(
            other,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&raw const data as isize),
            SMTO_ABORTIFHUNG,
            3000,
            None,
        );
        done.0 != 0
    }
}

unsafe fn handed(window: HWND, l: LPARAM) -> LRESULT {
    let data = &*(l.0 as *const COPYDATASTRUCT);
    if data.dwData != HANDED {
        return LRESULT(0);
    }
    let text = if data.cbData == 0 || data.lpData.is_null() {
        String::new()
    } else {
        let units = data.cbData as usize / 2;
        let bytes = std::slice::from_raw_parts(data.lpData.cast::<u8>(), units * 2);
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    };
    if let Some(place) = Place::read(&text) {
        on_app(|app| app.show(place));
    }
    if IsIconic(window).as_bool() {
        let _ = ShowWindow(window, SW_RESTORE);
    }
    let _ = SetForegroundWindow(window);
    LRESULT(1)
}

fn point(l: LPARAM) -> (i32, i32) {
    let x = (l.0 & 0xffff) as u16 as i16;
    let y = ((l.0 >> 16) & 0xffff) as u16 as i16;
    (i32::from(x), i32::from(y))
}

/// Resizing at the edges, moving at the top, everything else is ours.
fn part_of_frame(window: HWND, l: LPARAM) -> u32 {
    let (sx, sy) = point(l);
    let (x, y) = win::to_client(window, sx, sy);
    let r = win::rect_of(window);
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let scale = win::scale(window);
    let edge = (6.0 * scale) as i32;
    if !win::zoomed(window) {
        let corner = edge * 2;
        let (left, right) = (x < edge, x >= w - edge);
        let (top, bottom) = (y < edge, y >= h - edge);
        let (near_left, near_right) = (x < corner, x >= w - corner);
        if top || bottom || left || right {
            let up = y < corner;
            let down = y >= h - corner;
            return match () {
                () if up && near_left => HTTOPLEFT,
                () if up && near_right => HTTOPRIGHT,
                () if down && near_left => HTBOTTOMLEFT,
                () if down && near_right => HTBOTTOMRIGHT,
                () if top => HTTOP,
                () if bottom => HTBOTTOM,
                () if left => HTLEFT,
                () => HTRIGHT,
            };
        }
    }
    let (x, y) = (x as f32 / scale, y as f32 / scale);
    with_app(|app| {
        if app.m.card.is_some() || y >= TITLE {
            return HTCLIENT;
        }
        if app.scene.maximize.contains(x, y) {
            return HTMAXBUTTON;
        }
        match app.scene.find(x, y) {
            None if app.scene.spot(x, y) == Some(Spot::Part(Part::Top)) => HTCAPTION,
            _ => HTCLIENT,
        }
    })
    .unwrap_or(HTCLIENT)
}

unsafe extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(done) = shell::menu_message(message, w, l) {
        return done;
    }
    match message {
        WM_NCCALCSIZE if w.0 != 0 => {
            win::whole(window, l);
            return LRESULT(0);
        }
        // Without this Windows paints its old frame when the window loses the keyboard.
        WM_NCACTIVATE => return DefWindowProcW(window, message, w, LPARAM(-1)),
        WM_NCHITTEST => return LRESULT(part_of_frame(window, l) as isize),
        WM_NCMOUSEMOVE if w.0 as u32 == HTMAXBUTTON => {
            win::watch_leave(window, true);
            let (x, y) = point(l);
            let (x, y) = win::to_client(window, x, y);
            on_app(|app| {
                let scale = app.scene.scale;
                app.pointer = Some((x as f32 / scale, y as f32 / scale));
                app.light();
            });
            return LRESULT(0);
        }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if w.0 as u32 == HTMAXBUTTON => return LRESULT(0),
        WM_NCLBUTTONUP if w.0 as u32 == HTMAXBUTTON => {
            on_app(|app| app.act(Act::Maximize));
            return LRESULT(0);
        }
        WM_NCMOUSELEAVE => on_app(App::left),
        WM_ERASEBKGND => return LRESULT(1),
        WM_GETMINMAXINFO => {
            let scale = win::scale(window);
            let info = &mut *(l.0 as *mut MINMAXINFO);
            info.ptMinTrackSize.x = (SMALLEST.0 * scale) as i32;
            info.ptMinTrackSize.y = (SMALLEST.1 * scale) as i32;
            return LRESULT(0);
        }
        WM_WINDOWPOSCHANGED => {
            let done = DefWindowProcW(window, message, w, l);
            follow(window);
            return done;
        }
        WM_SIZE if w.0 as u32 != SIZE_MINIMIZED => {
            let (width, height) = point(l);
            on_app(|app| app.resized(width, height));
            return LRESULT(0);
        }
        WM_DPICHANGED => {
            let r = *(l.0 as *const RECT);
            with_app(|app| {
                app.scene.scale = win::scale(window);
                app.dress();
            });
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            let (wide, high) = (r.right - r.left, r.bottom - r.top);
            let _ = SetWindowPos(window, None, r.left, r.top, wide, high, flags);
            on_app(App::all_stale);
            return LRESULT(0);
        }
        WM_LATER => {
            later(window);
            return LRESULT(0);
        }
        WM_COPYDATA => return handed(window, l),
        WM_CLOSE => {
            if closes() {
                let _ = DestroyWindow(window);
            }
            return LRESULT(0);
        }
        WM_ENDSESSION if w.0 != 0 => {
            with_app(App::save);
            return LRESULT(0);
        }
        WM_DESTROY => {
            drag::stop(window);
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => {}
    }
    let done = with_app(|app| {
        let done = app.on(message, w, l);
        if done {
            app.settle();
        }
        done
    });
    if done == Some(true) {
        LRESULT(0)
    } else {
        DefWindowProcW(window, message, w, l)
    }
}

/// Saves what is to be remembered. Running work keeps the window open until the user says otherwise.
fn closes() -> bool {
    with_app(|app| {
        app.save();
        let stay = app.busy() && !std::mem::replace(&mut app.warned, true);
        if stay {
            app.complain(t("Vẫn còn việc đang chạy. Đóng lần nữa để dừng và thoát.").into());
            app.settle();
        } else {
            app.stop_all();
        }
        !stay
    })
    .unwrap_or(false)
}

/// Windows runs a message loop of its own in these, so the app must not be borrowed.
fn later(window: HWND) {
    let list = with_app(|app| std::mem::take(&mut app.later)).unwrap_or_default();
    for one in list {
        let (own, done) = match one {
            Later::Drag(paths) => (false, drag::out(window, &paths)),
            Later::WindowsMenu(paths, x, y) => (true, shell::menu(window, &paths, x, y)),
            Later::OpenWith(path) => (true, shell::open_with(window.0 as isize, &path)),
            Later::Properties(path) => (true, shell::properties(window.0 as isize, &path)),
        };
        on_app(|app| {
            app.pulled(Pull::Left);
            app.press_lost();
            if let (true, Err(err)) = (own, done) {
                // Somebody changed their mind.
                if err.code().0 as u32 != 0x8007_04c7 {
                    app.complain(crate::services::jobs::explain(&err.into()));
                }
            }
            app.refresh();
        });
    }
}

impl App {
    fn stop_all(&mut self) {
        use std::sync::atomic::Ordering;
        for job in &self.m.jobs {
            if let crate::ui::model::JobState::Running(progress) = &job.state {
                progress.paused.store(false, Ordering::Relaxed);
                progress.cancel.store(true, Ordering::Relaxed);
            }
        }
        if let Some(question) = self.asking.take() {
            let _ = question.answer.send(crate::services::jobs::Answer::Stop);
        }
        self.questions.clear();
        // Half a file is taken away again before the program ends.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while self.busy() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(30));
            while let Ok(event) = self.events.try_recv() {
                if let crate::services::events::Event::Finished(id, _) = event {
                    self.m.jobs.retain(|job| job.id != id);
                }
            }
        }
    }

    /// Returns true when the message has been dealt with.
    fn on(&mut self, message: u32, w: WPARAM, l: LPARAM) -> bool {
        let scale = self.scene.scale;
        let (px, py) = point(l);
        let (x, y) = (px as f32 / scale, py as f32 / scale);
        match message {
            WM_EVENT => self.take_events(),
            WM_TIMER if w.0 == FLOATS => {}
            WM_TIMER => self.timer(w.0),
            WM_MOUSEMOVE => self.moved(x, y),
            win::LEFT => self.left(),
            WM_LBUTTONDOWN => self.down(x, y, false),
            WM_LBUTTONDBLCLK => self.down(x, y, true),
            WM_LBUTTONUP => self.up(x, y),
            WM_RBUTTONUP => self.right_click(x, y),
            WM_MBUTTONUP => self.middle_click(x, y),
            WM_XBUTTONUP => {
                if (w.0 >> 16) & 0xffff == 1 {
                    self.go_back();
                } else {
                    self.go_ahead();
                }
            }
            WM_CAPTURECHANGED => {
                if l.0 != self.win.0 as isize {
                    self.press_lost();
                }
            }
            WM_MOUSEWHEEL => {
                let (cx, cy) = win::to_client(self.win, px, py);
                let notches = f32::from((w.0 >> 16) as u16 as i16) / WHEEL_DELTA as f32;
                self.wheel(cx as f32 / scale, cy as f32 / scale, notches);
            }
            WM_KEYDOWN => return self.key(VIRTUAL_KEY(w.0 as u16), false),
            WM_SYSKEYDOWN => return self.key(VIRTUAL_KEY(w.0 as u16), true),
            WM_CHAR => self.letter(w.0 as u16),
            WM_CLIPBOARDUPDATE => self.see_clipboard(),
            WM_DEVICECHANGE => {
                self.see_drives();
                return false;
            }
            WM_ACTIVATE => {
                if w.0 & 0xffff == WA_INACTIVE as usize {
                    if matches!(self.m.card, Some(crate::ui::model::Card::Menu(_))) {
                        self.close_card();
                    }
                } else {
                    self.see_drives();
                }
                return false;
            }
            WM_SETTINGCHANGE | WM_DISPLAYCHANGE => {
                self.scene.gfx.recover();
                self.dress();
            }
            _ => return false,
        }
        true
    }
}
