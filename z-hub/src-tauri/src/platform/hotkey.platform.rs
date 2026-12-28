use crate::core::hotkey::Hotkey;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_NOREPEAT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_APP, WM_HOTKEY, WM_QUIT,
    WM_USER,
};
use winz_shared::{t, tf, WinZError, WinZResult};

const HOTKEY_ID: i32 = 1;
const REPLY_TIMEOUT: Duration = Duration::from_secs(3);

struct Request {
    hotkey: Option<Hotkey>,
    reply: Sender<Result<(), String>>,
}

pub struct HotkeyListener {
    thread_id: u32,
    requests: Sender<Request>,
}

impl HotkeyListener {
    pub fn start(on_press: impl Fn() + Send + 'static) -> WinZResult<Self> {
        let (requests, inbox) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        std::thread::Builder::new()
            .name("z-hub-hotkey".to_string())
            .spawn(move || listen(&inbox, &ready, on_press))?;
        let thread_id = started.recv_timeout(REPLY_TIMEOUT).map_err(|_| {
            WinZError::Platform(t("bộ nghe phím khẩn cấp không khởi động được").to_string())
        })?;
        Ok(Self {
            thread_id,
            requests,
        })
    }

    pub fn register(&self, hotkey: Hotkey) -> WinZResult<()> {
        self.request(Some(hotkey))
    }

    pub fn release(&self) -> WinZResult<()> {
        self.request(None)
    }

    fn request(&self, hotkey: Option<Hotkey>) -> WinZResult<()> {
        let stopped = || WinZError::Platform(t("bộ nghe phím khẩn cấp không chạy").to_string());
        let (reply, answer) = mpsc::channel();
        self.requests
            .send(Request { hotkey, reply })
            .map_err(|_| stopped())?;
        // SAFETY: the thread created its message queue before it published its id.
        unsafe { PostThreadMessageW(self.thread_id, WM_APP, WPARAM(0), LPARAM(0)) }
            .map_err(|_| stopped())?;
        answer
            .recv_timeout(REPLY_TIMEOUT)
            .map_err(|_| stopped())?
            .map_err(WinZError::Platform)
    }
}

impl Drop for HotkeyListener {
    fn drop(&mut self) {
        // SAFETY: only a thread id and a message without pointers are passed.
        let _ = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

fn listen(inbox: &Receiver<Request>, ready: &Sender<u32>, on_press: impl Fn()) {
    let mut message = MSG::default();
    // SAFETY: `message` is a valid MSG for the whole loop; PeekMessageW creates the queue.
    unsafe {
        let _ = PeekMessageW(&mut message, None, WM_USER, WM_USER, PM_NOREMOVE);
        if ready.send(GetCurrentThreadId()).is_err() {
            return;
        }
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            match message.message {
                WM_HOTKEY => on_press(),
                WM_APP => {
                    for request in inbox.try_iter() {
                        let _ = request.reply.send(replace(request.hotkey));
                    }
                }
                _ => {}
            }
        }
    }
}

fn replace(hotkey: Option<Hotkey>) -> Result<(), String> {
    // SAFETY: runs on the thread that owns the registration.
    let _ = unsafe { UnregisterHotKey(None, HOTKEY_ID) };
    let Some(hotkey) = hotkey else {
        return Ok(());
    };
    let modifiers = HOT_KEY_MODIFIERS(hotkey.modifiers) | MOD_NOREPEAT;
    // SAFETY: runs on the thread that receives WM_HOTKEY.
    unsafe { RegisterHotKey(None, HOTKEY_ID, modifiers, hotkey.virtual_key) }.map_err(|err| {
        tf(
            "Windows không cho dùng phím này, có thể app khác đang giữ ({})",
            &[&err],
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_a_conflict_instead_of_pretending_to_register() {
        let hotkey = Hotkey::parse("Ctrl+Alt+Shift+Win+F11").expect("valid");
        let first = HotkeyListener::start(|| {}).expect("first listener");
        let second = HotkeyListener::start(|| {}).expect("second listener");
        first.register(hotkey).expect("free hotkey registers");
        assert!(second.register(hotkey).is_err());
        first
            .register(hotkey)
            .expect("same owner can register again");
        first.release().expect("released");
        second.register(hotkey).expect("free after the release");
    }
}
