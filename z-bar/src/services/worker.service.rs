//! Slow work happens on other threads; results come back as events.
use crate::core::apps::Entry;
use crate::core::machine::Machine;
use crate::core::usage::{ProcRow, Sample};
use crate::platform::apps::Image;
use crate::platform::audio::{Audio, Speaker};
use crate::platform::hwnd;
use crate::platform::notes::Note;
use crate::platform::stats::{Need, Sampler};
use crate::platform::tray::Icon;
use crate::platform::weather::Weather;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_EVENT: u32 = WM_APP + 1;

pub enum Event {
    Stats(Box<Sample>, Option<Vec<ProcRow>>),
    Machine(Box<Machine>),
    Entries(Vec<Entry>),
    Icon(String, Option<Image>),
    Audio(Option<Audio>),
    Brightness(Option<f32>),
    Notes(Option<Vec<Note>>),
    Weather(Option<Weather>),
    Tray(Vec<Icon>),
    Config,
    GuardGone,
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
}

type Job = Box<dyn FnOnce(&Outbox) + Send>;

/// One thread that does one thing after the other.
pub struct Worker {
    jobs: Sender<Job>,
}

impl Worker {
    pub fn start(name: &str, for_shell: bool, out: Outbox) -> std::io::Result<Self> {
        let (jobs, inbox) = channel::<Job>();
        std::thread::Builder::new()
            .name(name.to_string())
            .spawn(move || {
                com(for_shell);
                for job in inbox {
                    job(&out);
                }
            })?;
        Ok(Self { jobs })
    }

    pub fn run(&self, job: impl FnOnce(&Outbox) + Send + 'static) {
        let _ = self.jobs.send(Box::new(job));
    }
}

fn com(for_shell: bool) {
    let kind = if for_shell {
        COINIT_APARTMENTTHREADED
    } else {
        COINIT_MULTITHREADED
    };
    // SAFETY: called once at the start of a thread of our own.
    unsafe {
        let _ = CoInitializeEx(None, kind);
    }
}

/// A value the user drags around. Only the newest one is worth applying.
#[derive(Clone, Default)]
pub struct Latest(Arc<Mutex<Option<f32>>>);

impl Latest {
    /// `true` when nobody is on the way to take it yet.
    pub fn put(&self, value: f32) -> bool {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(value)
            .is_none()
    }

    pub fn take(&self) -> Option<f32> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Watch {
    pub gpu: bool,
    pub table: bool,
    pub paused: bool,
}

struct Shared {
    watch: Mutex<Watch>,
    changed: Condvar,
}

/// Measures the computer: every two seconds for the pills, every second for the Task Manager.
pub struct Meter {
    shared: Arc<Shared>,
}

impl Meter {
    pub fn start(watch: Watch, out: Outbox) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            watch: Mutex::new(watch),
            changed: Condvar::new(),
        });
        let own = shared.clone();
        std::thread::Builder::new()
            .name("meter".into())
            .spawn(move || measure(&own, &out))?;
        Ok(Self { shared })
    }

    pub fn watch(&self, watch: Watch) {
        let mut now = self
            .shared
            .watch
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if *now != watch {
            *now = watch;
            self.shared.changed.notify_all();
        }
    }
}

fn measure(shared: &Shared, out: &Outbox) {
    com(false);
    let mut sampler = Sampler::default();
    let mut speaker: Option<Speaker> = None;
    let mut heard = None;
    let mut round = 0u32;
    let mut watch = *shared.watch.lock().unwrap_or_else(PoisonError::into_inner);
    loop {
        if !watch.paused {
            let sample = sampler.sample(Need {
                gpu: watch.gpu || watch.table,
                details: watch.table,
            });
            let table = watch.table.then(|| sampler.processes());
            out.send(Event::Stats(Box::new(sample), table));
            // Another speaker may have been chosen in the meantime.
            if round.is_multiple_of(5) {
                speaker = Speaker::current().ok();
            }
            let now = speaker.as_ref().and_then(|s| s.read().ok());
            if heard != Some(now) {
                heard = Some(now);
                out.send(Event::Audio(now));
            }
            round = round.wrapping_add(1);
        }
        let pause = Duration::from_millis(match (round, watch.table) {
            // Rates need two looks, so the second one comes soon.
            (0..=1, _) => 300,
            (_, true) => 1000,
            _ => 2000,
        });
        let guard = shared.watch.lock().unwrap_or_else(PoisonError::into_inner);
        let before = watch;
        let (guard, _) = shared
            .changed
            .wait_timeout_while(guard, pause, |now| *now == before || now.paused)
            .unwrap_or_else(PoisonError::into_inner);
        watch = *guard;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_value_is_applied() {
        let level = Latest::default();
        assert!(level.put(0.1), "somebody has to come and take it");
        assert!(
            !level.put(0.2) && !level.put(0.3),
            "that somebody is on the way"
        );
        assert_eq!(level.take(), Some(0.3));
        assert_eq!(level.take(), None);
        assert!(level.put(0.4));
    }
}
