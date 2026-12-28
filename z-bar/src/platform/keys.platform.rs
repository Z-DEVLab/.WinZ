//! The emergency key, the Windows key, and shortcuts of Windows itself.
use super::hwnd;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use winz_shared::Hotkey;

/// Marks keys this program sends, so its own hook lets them pass.
const OURS: usize = 0x5749_4e5a;
pub const WM_WIN_KEY: u32 = WM_APP + 3;

/// Listens on a thread of its own, so the way back works even when the bar hangs. The key stays
/// registered until the program ends. `false`: another program holds the key.
pub fn emergency(key: Hotkey, on_press: impl Fn() + Send + 'static) -> bool {
    let (tell, told) = mpsc::channel();
    let thread = std::thread::Builder::new().name("emergency-key".into());
    let started = thread.spawn(move || {
        let modifiers = HOT_KEY_MODIFIERS(key.modifiers) | MOD_NOREPEAT;
        // SAFETY: the message loop below runs on the thread that registers the key.
        unsafe {
            let ok = RegisterHotKey(None, 1, modifiers, key.virtual_key).is_ok();
            let _ = tell.send(ok);
            let mut message = MSG::default();
            while ok && GetMessageW(&mut message, None, 0, 0).0 > 0 {
                if message.message == WM_HOTKEY {
                    on_press();
                }
            }
        }
    });
    started.is_ok() && told.recv_timeout(Duration::from_secs(3)).unwrap_or(false)
}

fn press(key: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    Default::default()
                },
                dwExtraInfo: OURS,
                ..Default::default()
            },
        },
    }
}

fn send(keys: &[(VIRTUAL_KEY, bool)]) {
    let input: Vec<INPUT> = keys.iter().map(|&(key, up)| press(key, up)).collect();
    // SAFETY: the array is passed with the size of its items.
    unsafe {
        SendInput(&input, std::mem::size_of::<INPUT>() as i32);
    }
}

/// The Windows key together with a letter.
pub fn win_with(letter: u8) {
    let key = VIRTUAL_KEY(u16::from(letter.to_ascii_uppercase()));
    send(&[(VK_LWIN, false), (key, false), (key, true), (VK_LWIN, true)]);
}

pub fn down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: no pointers are passed.
    unsafe { GetKeyState(i32::from(key.0)) < 0 }
}

static LISTENER: AtomicIsize = AtomicIsize::new(0);
static HELD: AtomicBool = AtomicBool::new(false);
static MIXED: AtomicBool = AtomicBool::new(false);

/// While this lives, a tap on the Windows key opens our Start instead of the one of Windows.
pub struct WinKey(HHOOK);

impl WinKey {
    pub fn listen(to: HWND) -> Option<Self> {
        LISTENER.store(to.0 as isize, Ordering::SeqCst);
        // SAFETY: the callback is a plain function and runs on this thread's message loop.
        unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), None, 0) }
            .ok()
            .map(Self)
    }
}

impl Drop for WinKey {
    fn drop(&mut self) {
        // SAFETY: the hook was made by `listen` and is removed once.
        unsafe {
            let _ = UnhookWindowsHookEx(self.0);
        }
    }
}

unsafe extern "system" fn on_key(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code >= 0 {
        let key = &*(data.0 as *const KBDLLHOOKSTRUCT);
        let down = matches!(message.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let win = key.vkCode == u32::from(VK_LWIN.0) || key.vkCode == u32::from(VK_RWIN.0);
        if key.dwExtraInfo != OURS {
            if win && down {
                if !HELD.swap(true, Ordering::SeqCst) {
                    MIXED.store(false, Ordering::SeqCst);
                }
            } else if win {
                if HELD.swap(false, Ordering::SeqCst) && !MIXED.load(Ordering::SeqCst) {
                    // Any key in between keeps the Start menu of Windows closed.
                    let unused = VIRTUAL_KEY(0xe8);
                    send(&[(unused, false), (unused, true)]);
                    let to = LISTENER.load(Ordering::SeqCst);
                    let _ = PostMessageW(Some(hwnd(to)), WM_WIN_KEY, WPARAM(0), LPARAM(0));
                }
            } else if down && HELD.load(Ordering::SeqCst) {
                MIXED.store(true, Ordering::SeqCst);
            }
        }
    }
    CallNextHookEx(None, code, message, data)
}
