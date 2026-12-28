//! Hears what apps tell the tray of Windows. `Shell_NotifyIcon` sends everything to the first
//! window of the class `Shell_TrayWnd`, so one of ours stands in front of Explorer's and passes
//! each message on. Explorer keeps knowing every icon, and nothing is lost when this one goes.
use super::{hwnd, taskbar, windows as wins};
use crate::core::tray::{
    as_modify, guid_of, heard, packed, solid, Ask, Book, Id, Known, Note, Press, SharedBar,
    TrayIcon, Whereabouts,
};
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::core::{w, Owned, BOOL, GUID, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    COLORREF, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateSolidBrush, DeleteDC, DeleteObject, FillRect,
    GdiFlush, GetObjectW, SelectObject, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBRUSH,
};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThreadId, OpenProcess, INFINITE, PROCESS_SYNCHRONIZE,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::Shell::{
    SHAllocShared, SHFreeShared, SHLockShared, SHUnlockShared, Shell_NotifyIconGetRect,
    NOTIFYICONIDENTIFIER,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use winz_glass::picture::Image;

pub type Icon = TrayIcon<Image>;

const CLASS: PCWSTR = w!("Shell_TrayWnd");
const CORNER: PCWSTR = w!("TrayNotifyWnd");
const TICK_MS: u32 = 200;
/// While apps answer, nothing may stand before us for long.
const FIRST_TICK_MS: u32 = 15;
const FIRST_TICKS: u32 = 200;
/// Hiding the taskbar makes Explorer raise it a few more times, so we wait until that is over.
const STEADY_TICKS: u32 = 25;
/// When apps whose icon is still missing are asked once more. What they said went to Explorer.
const ASK_AGAIN: [u32; 2] = [70, 140];
const RAISES: usize = 4;
const SWEEP_EVERY: u32 = 10;
const EXPLORER_BACK_MS: u32 = 50;
const PATIENCE_MS: u32 = 4000;
const PLACE_FOR: Duration = Duration::from_secs(3);
const REGISTERED: u32 = 0xc000;
/// What `COPYDATASTRUCT::dwData` says about the piece that comes with it.
const ABOUT_BARS: usize = 0;
const ABOUT_ICONS: usize = 1;
const ABOUT_PLACE: usize = 3;

type Place = Arc<Mutex<Option<(Id, RECT, Instant)>>>;

struct Desk {
    real: Cell<isize>,
    front: Cell<isize>,
    round: Cell<u32>,
    /// Ticks since something last stood before us.
    steady: Cell<u32>,
    /// Apps still have to be asked, and whether loosely.
    ask: Cell<Option<bool>>,
    /// How they were asked, when they were.
    asked: Cell<Option<bool>>,
    book: RefCell<Book<Image>>,
    place: Place,
    told: Box<dyn Fn(Vec<Icon>)>,
}

thread_local! {
    static DESK: RefCell<Option<std::rc::Rc<Desk>>> = const { RefCell::new(None) };
}

pub struct Tray {
    thread: Option<JoinHandle<()>>,
    id: u32,
    place: Place,
}

impl Tray {
    /// `told` gets all icons, on another thread, each time something has changed.
    pub fn start(told: impl Fn(Vec<Icon>) + Send + 'static) -> std::io::Result<Self> {
        let place = Place::default();
        let own = place.clone();
        let (ready, started) = channel();
        let thread = std::thread::Builder::new()
            .name("tray".into())
            .spawn(move || {
                // SAFETY: looking for a message gives this thread its queue.
                let id = unsafe {
                    let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE);
                    GetCurrentThreadId()
                };
                let _ = ready.send(id);
                listen(own, Box::new(told));
            })?;
        let id = started.recv().map_err(std::io::Error::other)?;
        Ok(Self {
            thread: Some(thread),
            id,
            place,
        })
    }

    /// Passes a click on. `at` is the pointer and `icon` the picture it hit, on the screen.
    pub fn press(&self, icon: &Icon, press: Press, at: (i32, i32), spot: RECT) {
        *self.place.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((icon.id, spot, Instant::now()));
        let to = hwnd(icon.id.win);
        // SAFETY: only numbers are passed; a window that is gone makes the calls fail.
        unsafe {
            // Without this the app could not bring its window or menu to the front.
            let _ = AllowSetForegroundWindow(owner(icon.id.win));
            for event in heard(press, icon.version) {
                let (w, l) = packed(icon.version, icon.id.uid, event, at);
                let _ = PostMessageW(Some(to), icon.message, WPARAM(w), LPARAM(l));
            }
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: the thread has a queue since `start`.
        unsafe {
            let _ = PostThreadMessageW(self.id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub fn double_click_ms() -> u64 {
    // SAFETY: no arguments.
    u64::from(unsafe { GetDoubleClickTime() })
}

pub fn owner(win: isize) -> u32 {
    let mut pid = 0;
    // SAFETY: a stale handle leaves the zero.
    unsafe { GetWindowThreadProcessId(hwnd(win), Some(&mut pid)) };
    pid
}

fn desk() -> Option<std::rc::Rc<Desk>> {
    DESK.with(|slot| slot.try_borrow().ok()?.clone())
}

fn listen(place: Place, told: Box<dyn Fn(Vec<Icon>)>) {
    let desk = std::rc::Rc::new(Desk {
        real: Cell::new(0),
        front: Cell::new(0),
        round: Cell::new(0),
        steady: Cell::new(0),
        ask: Cell::new(None),
        asked: Cell::new(None),
        book: RefCell::default(),
        place,
        told,
    });
    DESK.with(|slot| *slot.borrow_mut() = Some(desk.clone()));
    let mut first = true;
    loop {
        // Explorer first: it must never start while a window of ours looks like its taskbar.
        if let Some((real, explorer)) = explorer() {
            desk.real.set(real.0 as isize);
            if let Ok(front) = Front::new(real) {
                desk.front.set(front.0 .0 as isize);
                desk.round.set(0);
                desk.steady.set(0);
                desk.ask.set(Some(std::mem::take(&mut first)));
                desk.asked.set(None);
                let _watch = Watch::new(real);
                let going_on = pump(Some(*explorer), INFINITE);
                desk.front.set(0);
                drop(front);
                if !going_on {
                    return;
                }
                desk.book.borrow_mut().clear();
                (desk.told)(Vec::new());
            }
        }
        if !pump(None, EXPLORER_BACK_MS) {
            return;
        }
    }
}

/// Until `end` or the time has come. Returns false when the thread is asked to stop.
fn pump(end: Option<HANDLE>, ms: u32) -> bool {
    let handles: Vec<HANDLE> = end.into_iter().collect();
    // SAFETY: the handle stays open during the call.
    unsafe {
        loop {
            let woke = MsgWaitForMultipleObjects(Some(&handles), false, ms, QS_ALLINPUT);
            if end.is_some() && woke == WAIT_OBJECT_0 {
                return true;
            }
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    return false;
                }
                DispatchMessageW(&message);
            }
            if end.is_none() {
                return true;
            }
        }
    }
}

/// The taskbar of Explorer and the process behind it.
fn explorer() -> Option<(HWND, Owned<HANDLE>)> {
    let real = taskbar::of_explorer()?;
    // SAFETY: the handle is closed by `Owned`.
    let process = unsafe {
        OpenProcess(PROCESS_SYNCHRONIZE, false, owner(real.0 as isize))
            .map(|handle| Owned::new(handle))
            .ok()?
    };
    Some((real, process))
}

/// The window apps find instead of the taskbar. It is never seen.
struct Front(HWND);

impl Front {
    fn new(real: HWND) -> windows::core::Result<Self> {
        // SAFETY: class names are constants, the window procedure lives as long as the program.
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            for (class, handler) in [
                (
                    CLASS,
                    on_message as unsafe extern "system" fn(_, _, _, _) -> _,
                ),
                (CORNER, plain),
            ] {
                RegisterClassW(&WNDCLASSW {
                    lpfnWndProc: Some(handler),
                    hInstance: instance,
                    lpszClassName: class,
                    ..Default::default()
                });
            }
            let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let win = CreateWindowExW(
                ex,
                CLASS,
                None,
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            )?;
            let front = Self(win);
            // Told apart from the real one by this, in every program of WinZ.
            SetPropW(
                win,
                &HSTRING::from(winz_shared::TRAY_MARK),
                Some(HANDLE(1 as _)),
            )?;
            // Some apps look for this part to place a window next to the clock.
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                CORNER,
                None,
                WS_CHILD,
                0,
                0,
                0,
                0,
                Some(win),
                None,
                Some(instance),
                None,
            )?;
            ChangeWindowMessageFilterEx(win, WM_COPYDATA, MSGFLT_ALLOW, None)?;
            cover(win, real);
            SetTimer(Some(win), 1, FIRST_TICK_MS, None);
            Ok(front)
        }
    }
}

impl Drop for Front {
    fn drop(&mut self) {
        // SAFETY: the window belongs to this thread.
        unsafe {
            let _ = RemovePropW(self.0, &HSTRING::from(winz_shared::TRAY_MARK));
            let _ = DestroyWindow(self.0);
        }
    }
}

/// Explorer raises its taskbar by itself, mostly when an icon comes. Hearing of it at once keeps
/// the moment short in which apps would find that one.
struct Watch(HWINEVENTHOOK);

impl Watch {
    fn new(real: HWND) -> Self {
        // SAFETY: the callback is a function of this program and runs on this thread.
        unsafe {
            let mut process = 0;
            let thread = GetWindowThreadProcessId(real, Some(&mut process));
            Self(SetWinEventHook(
                EVENT_OBJECT_SHOW,
                EVENT_OBJECT_LOCATIONCHANGE,
                None,
                Some(moved),
                process,
                thread,
                WINEVENT_OUTOFCONTEXT,
            ))
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: made on this thread.
        unsafe {
            let _ = UnhookWinEvent(self.0);
        }
    }
}

unsafe extern "system" fn moved(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    if let Some(desk) = desk().filter(|desk| desk.front.get() != 0) {
        if !stand_in_front(&desk) {
            desk.steady.set(0);
        }
    }
}

/// Apps ask where the taskbar is, so ours is in the same place.
unsafe fn cover(win: HWND, real: HWND) {
    let part = |of: HWND| FindWindowExW(Some(of), None, CORNER, None).ok();
    let mut to = RECT::default();
    let mut now = RECT::default();
    let still = SWP_NOACTIVATE | SWP_NOZORDER;
    if GetWindowRect(real, &mut to).is_ok() && GetWindowRect(win, &mut now).is_ok() && to != now {
        let (w, h) = (to.right - to.left, to.bottom - to.top);
        let _ = SetWindowPos(win, None, to.left, to.top, w, h, still);
    }
    let (Some(own), Some(theirs)) = (part(win), part(real)) else {
        return;
    };
    if GetWindowRect(theirs, &mut to).is_ok() && GetWindowRect(own, &mut now).is_ok() && to != now {
        let mut corner = POINT {
            x: to.left,
            y: to.top,
        };
        let _ = windows::Win32::Graphics::Gdi::ScreenToClient(win, &mut corner);
        let (w, h) = (to.right - to.left, to.bottom - to.top);
        let _ = SetWindowPos(own, None, corner.x, corner.y, w, h, still);
    }
}

/// Returns true when apps found our window first already. Raising it once may only put it among those on
/// top, behind the taskbar.
fn stand_in_front(desk: &Desk) -> bool {
    let front = hwnd(desk.front.get());
    let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
    for raised in 0..RAISES {
        // SAFETY: the window belongs to this thread.
        unsafe {
            if FindWindowW(CLASS, None).ok() == Some(front) {
                return raised == 0;
            }
            let _ = SetWindowPos(front, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
        }
    }
    false
}

/// Apps add their icon again when Explorer tells them that its taskbar is new. Only the windows
/// that own an icon hear it from us: to all others it would look like a crash of Explorer, and
/// some programs then start over or give up. `loose` also asks apps whose icon has a GUID;
/// Windows does not tell which of their windows it is, so all windows of that program hear it.
fn ask_apps(desk: &Desk, loose: bool, missing: bool) {
    // SAFETY: a constant name; only numbers are passed.
    unsafe {
        let message = RegisterWindowMessageW(w!("TaskbarCreated"));
        let mut apps = owners(loose);
        // Explorer knows best that its taskbar is not new.
        let explorer = owner(desk.real.get());
        apps.retain(|&win| owner(win) != explorer);
        if missing {
            let icons = desk.book.borrow().shown();
            let here: Vec<String> = icons.iter().map(|icon| wins::exe(icon.id.win)).collect();
            apps.retain(|&win| !here.contains(&wins::exe(win)));
        }
        stand_in_front(desk);
        for win in apps {
            let _ = PostMessageW(Some(hwnd(win)), message, WPARAM(0), LPARAM(0));
        }
    }
}

/// The windows Explorer has an icon of. Finding them disturbs nobody.
pub fn owners(loose: bool) -> Vec<isize> {
    let known: Vec<(Known, bool)> = known_icons()
        .into_iter()
        .map(|one| {
            let there = loose && one.guid.is_some_and(|guid| has_icon(0, 0, guid));
            (one, there)
        })
        .collect();
    let mut out = all_windows();
    out.retain(|&win| {
        let exe = wins::exe(win);
        let mut own = known.iter().filter(|(one, _)| one.belongs_to(&exe));
        own.any(|(one, there)| *there || one.uid.is_some_and(|uid| has_icon(win, uid, 0)))
    });
    out
}

fn has_icon(win: isize, uid: u32, guid: u128) -> bool {
    let ask = NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: hwnd(win),
        uID: uid,
        guidItem: GUID::from_u128(guid),
    };
    // SAFETY: the structure carries its size.
    unsafe { Shell_NotifyIconGetRect(&ask) }.is_ok()
}

/// Also those that only exist for messages.
fn all_windows() -> Vec<isize> {
    unsafe extern "system" fn add(win: HWND, out: LPARAM) -> BOOL {
        (*(out.0 as *mut Vec<isize>)).push(win.0 as isize);
        BOOL(1)
    }
    let mut out: Vec<isize> = Vec::new();
    // SAFETY: the callback only runs during this call, while `out` is alive.
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM((&raw mut out) as isize));
        let mut last = None;
        while let Ok(win) = FindWindowExW(Some(HWND_MESSAGE), last, None, None) {
            out.push(win.0 as isize);
            last = Some(win);
        }
    }
    out
}

/// What Windows remembers of every icon it has ever shown.
fn known_icons() -> Vec<Known> {
    let mut out = Vec::new();
    // SAFETY: keys are closed by `Owned`, buffers are passed with their length.
    unsafe {
        let mut root = HKEY::default();
        let path = w!("Control Panel\\NotifyIconSettings");
        if RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_READ, &mut root).is_err() {
            return out;
        }
        let root = Owned::new(root);
        for i in 0.. {
            let mut name = [0u16; 64];
            let mut n = name.len() as u32;
            let key = Some(PWSTR(name.as_mut_ptr()));
            if RegEnumKeyExW(*root, i, key, &mut n, None, None, None, None).is_err() {
                break;
            }
            let key = PCWSTR(name.as_ptr());
            let words = |what: PCWSTR| {
                let mut out = [0u16; 1024];
                let mut size = size_of_val(&out) as u32;
                let to = Some(out.as_mut_ptr().cast());
                RegGetValueW(*root, key, what, RRF_RT_REG_SZ, None, to, Some(&mut size))
                    .is_ok()
                    .then(|| super::text(&out))
            };
            let mut uid = 0u32;
            let mut size = size_of::<u32>() as u32;
            let to = Some((&raw mut uid).cast());
            let numbered = RegGetValueW(
                *root,
                key,
                w!("UID"),
                RRF_RT_REG_DWORD,
                None,
                to,
                Some(&mut size),
            );
            if let Some(exe) = words(w!("ExecutablePath")) {
                out.push(Known {
                    exe,
                    uid: numbered.is_ok().then_some(uid),
                    guid: words(w!("IconGuid")).as_deref().and_then(guid_of),
                });
            }
        }
    }
    out
}

unsafe extern "system" fn plain(win: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(win, message, w, l)
}

unsafe extern "system" fn on_message(win: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(desk) = desk().filter(|desk| desk.front.get() == win.0 as isize) else {
        return DefWindowProcW(win, message, w, l);
    };
    match message {
        WM_COPYDATA => {
            let data = &*(l.0 as *const COPYDATASTRUCT);
            return copied(&desk, w, data);
        }
        WM_TIMER => {
            tick(&desk);
            return LRESULT(0);
        }
        // Nobody can bring it to the screen, close it or switch it off.
        WM_WINDOWPOSCHANGING => {
            (*(l.0 as *mut WINDOWPOS)).flags &= !SWP_SHOWWINDOW;
            return LRESULT(0);
        }
        WM_CLOSE | WM_COMMAND => return pass_on(&desk, message, w, l),
        // Messages with a registered name go to all windows, so Explorer gets its own.
        WM_USER..REGISTERED => return pass_on(&desk, message, w, l),
        _ => {}
    }
    DefWindowProcW(win, message, w, l)
}

/// What was posted is posted on; who waits for an answer gets the one of Explorer.
unsafe fn pass_on(desk: &Desk, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if InSendMessage().as_bool() {
        return LRESULT(forward(desk, message, w, l));
    }
    let _ = PostMessageW(Some(hwnd(desk.real.get())), message, w, l);
    LRESULT(0)
}

unsafe fn forward(desk: &Desk, message: u32, w: WPARAM, l: LPARAM) -> isize {
    let mut answer = 0;
    let real = hwnd(desk.real.get());
    SendMessageTimeoutW(
        real,
        message,
        w,
        l,
        SMTO_ABORTIFHUNG,
        PATIENCE_MS,
        Some(&mut answer),
    );
    answer as isize
}

unsafe fn copied(desk: &Desk, from: WPARAM, data: &COPYDATASTRUCT) -> LRESULT {
    let on = |piece: &COPYDATASTRUCT| {
        forward(
            desk,
            WM_COPYDATA,
            from,
            LPARAM((&raw const *piece) as isize),
        )
    };
    let bytes = if data.lpData.is_null() {
        &[]
    } else {
        std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize)
    };
    match data.dwData {
        ABOUT_ICONS => {
            let mut answer = on(data);
            let Some(note) = Note::read(bytes) else {
                return LRESULT(answer);
            };
            if answer == 0 && note.ask == Ask::Add {
                // Explorer has it since before we asked. To the app that is as good as added.
                let mut again = as_modify(bytes);
                answer = on(&COPYDATASTRUCT {
                    lpData: again.as_mut_ptr().cast(),
                    ..*data
                });
            }
            if answer != 0 {
                write_down(desk, note);
            }
            stand_in_front(desk);
            LRESULT(answer)
        }
        ABOUT_PLACE => {
            let own = place_of(desk, bytes);
            LRESULT(own.unwrap_or_else(|| on(data)))
        }
        ABOUT_BARS => {
            let handed = hand_over(bytes, owner(desk.real.get()), |piece| {
                on(&COPYDATASTRUCT {
                    lpData: piece.as_ptr().cast_mut().cast(),
                    ..*data
                })
            });
            LRESULT(handed.unwrap_or_else(|| on(data)))
        }
        _ => LRESULT(on(data)),
    }
}

/// `SHAppBarMessage` puts the rectangle into memory meant for the process of the window it finds,
/// which is ours. Explorer gets a copy of its own, and what it writes there goes back.
unsafe fn hand_over(bytes: &[u8], to: u32, send: impl FnOnce(&[u8]) -> isize) -> Option<isize> {
    let shared = SharedBar::read(bytes)?;
    let own = GetCurrentProcessId();
    let from = SHLockShared(HANDLE(shared.memory as _), own);
    if from.is_null() {
        return None;
    }
    let copy = SHAllocShared(Some(from), SharedBar::SIZE, to);
    let answer = (!copy.is_invalid()).then(|| {
        let answer = send(&shared.with(bytes, copy.0 as u64, to));
        let back = SHLockShared(copy, to);
        if !back.is_null() {
            let size = SharedBar::SIZE as usize;
            std::ptr::copy_nonoverlapping(back.cast::<u8>(), from.cast::<u8>(), size);
            let _ = SHUnlockShared(back);
        }
        let _ = SHFreeShared(copy, to);
        answer
    });
    let _ = SHUnlockShared(from);
    answer
}

fn write_down(desk: &Desk, note: Note) {
    let picture = note.icon.and_then(draw);
    let win = note.id.win;
    let app = || {
        let exe = wins::exe(win);
        let name = Path::new(&exe).file_stem();
        name.map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let changed = desk.book.borrow_mut().take(note, app, picture);
    if changed {
        tell(desk);
    }
}

fn tell(desk: &Desk) {
    let icons = desk.book.borrow().shown();
    (desk.told)(icons);
}

/// Apps open their window next to their icon. The one clicked last is on our panel.
fn place_of(desk: &Desk, bytes: &[u8]) -> Option<isize> {
    let clicked = *desk.place.lock().unwrap_or_else(PoisonError::into_inner);
    let (id, spot, _) = clicked.filter(|(.., at)| at.elapsed() < PLACE_FOR)?;
    let ask = Whereabouts::read(bytes).filter(|ask| ask.id.same(&id))?;
    Some(ask.answer((spot.left, spot.top), (spot.right, spot.bottom)))
}

fn tick(desk: &Desk) {
    let steady = if stand_in_front(desk) {
        desk.steady.get().saturating_add(1)
    } else {
        0
    };
    desk.steady.set(steady);
    if steady >= STEADY_TICKS || desk.round.get() >= FIRST_TICKS {
        if let Some(loose) = desk.ask.take() {
            ask_apps(desk, loose, false);
            desk.asked.set(Some(loose));
            desk.round.set(0);
        }
    }
    if let Some(loose) = desk.asked.get() {
        if ASK_AGAIN.contains(&desk.round.get()) {
            ask_apps(desk, loose, true);
        }
    }
    // SAFETY: stale handles only make these calls fail.
    unsafe {
        if !IsWindow(Some(hwnd(desk.real.get()))).as_bool() {
            if let Some(real) = taskbar::of_explorer() {
                desk.real.set(real.0 as isize);
            }
        }
        cover(hwnd(desk.front.get()), hwnd(desk.real.get()));
    }
    let round = desk.round.get().wrapping_add(1);
    desk.round.set(round);
    if round == FIRST_TICKS && desk.ask.get().is_none() {
        // SAFETY: the window belongs to this thread.
        unsafe { SetTimer(Some(hwnd(desk.front.get())), 1, TICK_MS, None) };
    }
    if round.is_multiple_of(SWEEP_EVERY) {
        // SAFETY: see above.
        let alive = |win| unsafe { IsWindow(Some(hwnd(win))) }.as_bool();
        let swept = desk.book.borrow_mut().sweep(alive);
        if swept {
            tell(desk);
        }
    }
}

/// Icons can be used from every program of the same user.
fn draw(raw: u32) -> Option<Image> {
    let icon = HICON(raw as i32 as isize as _);
    // SAFETY: everything made here is freed here; the pixels are read while the bitmap lives.
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info).ok()?;
        let mut size = BITMAP::default();
        let mono = info.hbmColor.is_invalid();
        let from = if mono { info.hbmMask } else { info.hbmColor };
        GetObjectW(
            from.into(),
            size_of::<BITMAP>() as i32,
            Some((&raw mut size).cast()),
        );
        for made in [info.hbmColor, info.hbmMask] {
            if !made.is_invalid() {
                let _ = DeleteObject(made.into());
            }
        }
        let (w, h) = (
            size.bmWidth,
            if mono {
                size.bmHeight / 2
            } else {
                size.bmHeight
            },
        );
        if !(1..=256).contains(&w) || !(1..=256).contains(&h) {
            return None;
        }
        let black = on_color(icon, w, h, COLORREF(0))?;
        let white = on_color(icon, w, h, COLORREF(0x00ff_ffff))?;
        Some(Image {
            w: w as u32,
            h: h as u32,
            bgra: solid(&black, &white),
        })
    }
}

unsafe fn on_color(icon: HICON, w: i32, h: i32, back: COLORREF) -> Option<Vec<u8>> {
    let header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    let dc = CreateCompatibleDC(None);
    let out = CreateDIBSection(Some(dc), &header, DIB_RGB_COLORS, &mut bits, None, 0)
        .ok()
        .and_then(|bitmap| {
            let before = SelectObject(dc, bitmap.into());
            let brush = CreateSolidBrush(back);
            let area = RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            };
            FillRect(dc, &area, brush);
            let _ = DeleteObject(brush.into());
            let done = DrawIconEx(dc, 0, 0, icon, w, h, 0, None::<HBRUSH>, DI_NORMAL);
            let _ = GdiFlush();
            let pixels = done.is_ok().then(|| {
                std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize).to_vec()
            });
            SelectObject(dc, before);
            let _ = DeleteObject(bitmap.into());
            pixels
        });
    let _ = DeleteDC(dc);
    out
}
