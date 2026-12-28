//! Tells when something changes in the folder that is shown.
use super::events::{Event, Outbox};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};

pub struct Eyes(Sender<Option<PathBuf>>);

impl Eyes {
    pub fn start(out: &Outbox) -> Self {
        let (to, inbox) = channel::<Option<PathBuf>>();
        out.run("watch", move |out| {
            let mut open: Option<RecommendedWatcher> = None;
            for mut next in inbox.iter() {
                // Only the newest wish counts.
                while let Ok(newer) = inbox.try_recv() {
                    next = newer;
                }
                drop(open.take());
                open = next.and_then(|folder| watch(out, folder));
            }
        });
        Self(to)
    }
    pub fn on(&self, folder: Option<PathBuf>) {
        let _ = self.0.send(folder);
    }
}

fn watch(out: &Outbox, folder: PathBuf) -> Option<RecommendedWatcher> {
    let (out, name) = (out.clone(), folder.clone());
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if event.is_ok_and(|event| !matches!(event.kind, EventKind::Access(_))) {
            out.send(Event::Changed(name.clone()));
        }
    })
    .ok()?;
    watcher.watch(&folder, RecursiveMode::NonRecursive).ok()?;
    Some(watcher)
}
