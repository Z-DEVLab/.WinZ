use super::jobs::{Outcome, Question};
use crate::core::item::Item;
use crate::platform::hwnd;
use rf_win::drives::Drive;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use winz_glass::picture::Image;

pub const WM_EVENT: u32 = WM_APP + 1;

pub enum Event {
    /// The answer to the question with this number.
    Listed(u64, Result<Vec<Item>, String>),
    Found(u64, Vec<Item>),
    Searched(u64),
    Drives(Vec<Drive>),
    Picture(String, Option<Image>),
    Count(PathBuf, usize),
    /// Something in the folder that is shown is different now.
    Changed(PathBuf),
    Config,
    Ask(u64, Question),
    Finished(u64, Box<Result<Outcome, String>>),
    /// Under its old name and under the new one.
    Renamed(PathBuf, Result<PathBuf, String>),
    /// A new folder or file that wants a name.
    Made(Result<PathBuf, String>),
    /// Something did not work, in words for the user.
    Trouble(String),
}

#[derive(Clone)]
pub struct Outbox {
    to: isize,
    events: Sender<Event>,
}

impl Outbox {
    pub fn new(to: isize, events: Sender<Event>) -> Self {
        Self { to, events }
    }

    pub fn send(&self, event: Event) {
        if self.events.send(event).is_ok() {
            // SAFETY: only numbers are passed; a window that is gone makes the call fail.
            unsafe {
                let _ = PostMessageW(Some(hwnd(self.to)), WM_EVENT, WPARAM(0), LPARAM(0));
            }
        }
    }

    /// Runs on a thread of its own: a network drive that does not answer must not hold up anything else.
    pub fn run(&self, name: &str, job: impl FnOnce(&Outbox) + Send + 'static) {
        let out = self.clone();
        let _ = std::thread::Builder::new()
            .name(name.to_string())
            .spawn(move || with_com(|| job(&out)));
    }
}

pub fn with_com(job: impl FnOnce()) {
    // SAFETY: paired calls on a thread of our own.
    unsafe {
        let ready = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        job();
        if ready {
            CoUninitialize();
        }
    }
}
