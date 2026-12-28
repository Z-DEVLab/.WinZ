//! Pictures of files and the number of things in folders. What was asked for last is done first, because that is
//! what the user looks at now.
use super::events::{Event, Outbox};
use crate::platform::folders::is_away;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use winz_glass::picture::{self, Image, Kind};

const THREADS: usize = 3;

pub enum Ask {
    Icon(PathBuf, i32),
    Content(PathBuf, i32),
    Count(PathBuf, bool),
}

#[derive(Default)]
struct Shared {
    asks: Mutex<Vec<(String, Ask)>>,
    new: Condvar,
}

pub struct Painters(Arc<Shared>);

impl Painters {
    pub fn start(out: &Outbox) -> Self {
        let shared = Arc::new(Shared::default());
        for _ in 0..THREADS {
            let shared = shared.clone();
            out.run("pictures", move |out| work(&shared, out));
        }
        Self(shared)
    }

    pub fn ask(&self, key: String, ask: Ask) {
        let mut asks = self.0.asks.lock().unwrap_or_else(PoisonError::into_inner);
        asks.push((key, ask));
        self.0.new.notify_one();
    }

    /// Forgets what nobody has started on. Returns the keys, so they can be asked for again.
    pub fn clear(&self) -> Vec<String> {
        let mut asks = self.0.asks.lock().unwrap_or_else(PoisonError::into_inner);
        asks.drain(..).map(|(key, _)| key).collect()
    }
}

fn work(shared: &Shared, out: &Outbox) {
    loop {
        let mut asks = shared.asks.lock().unwrap_or_else(PoisonError::into_inner);
        let (key, ask) = loop {
            match asks.pop() {
                Some(next) => break next,
                None => {
                    asks = shared
                        .new
                        .wait(asks)
                        .unwrap_or_else(PoisonError::into_inner)
                }
            }
        };
        drop(asks);
        let event = match ask {
            Ask::Icon(path, px) => Event::Picture(key, of(&path, px, Kind::Icon)),
            // Looking into a file that is only in the cloud would download it.
            Ask::Content(path, _) if is_away(&path) => Event::Picture(key, None),
            Ask::Content(path, px) => Event::Picture(key, of(&path, px, Kind::Content)),
            Ask::Count(path, hidden) => {
                let count =
                    crate::platform::folders::read(&path, hidden).map_or(0, |all| all.len());
                Event::Count(path, count)
            }
        };
        out.send(event);
    }
}

fn of(path: &std::path::Path, px: i32, kind: Kind) -> Option<Image> {
    picture::of(&path.to_string_lossy(), px, kind)
}
