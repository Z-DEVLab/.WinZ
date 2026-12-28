//! Looks through the folders below the one that is shown.
use super::events::{Event, Outbox};
use crate::core::item::{Item, Query};
use crate::platform::folders::{is_link, read};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const MOST: usize = 5000;
const EVERY: Duration = Duration::from_millis(120);

/// Stops looking when it is dropped.
pub struct Search(Arc<AtomicBool>);

impl Drop for Search {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

pub fn start(out: &Outbox, round: u64, from: PathBuf, text: &str, hidden: bool) -> Search {
    let stop = Arc::new(AtomicBool::new(false));
    let (own, query) = (stop.clone(), Query::new(text));
    out.run("search", move |out| {
        look(from, &query, hidden, &own, |found| {
            out.send(Event::Found(round, found));
        });
        if !own.load(Ordering::Relaxed) {
            out.send(Event::Searched(round));
        }
    });
    Search(stop)
}

/// Near folders come before far ones. The first folder itself is already on the screen.
fn look(
    from: PathBuf,
    query: &Query,
    hidden: bool,
    stop: &AtomicBool,
    mut tell: impl FnMut(Vec<Item>),
) {
    let mut next = VecDeque::from([(from, true)]);
    let (mut found, mut total, mut told) = (Vec::new(), 0, Instant::now());
    while let Some((folder, first)) = next.pop_front() {
        for item in read(&folder, hidden).unwrap_or_default() {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            if item.is_folder && !is_link(&item.path()) {
                next.push_back((item.path(), false));
            }
            if !first && query.finds(&item.name) {
                found.push(item);
                total += 1;
            }
        }
        let full = total >= MOST;
        if !found.is_empty() && (full || told.elapsed() >= EVERY) {
            tell(std::mem::take(&mut found));
            told = Instant::now();
        }
        if full {
            return;
        }
    }
    if !found.is_empty() {
        tell(found);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn finds_files_in_folders_below() {
        let dir = TempDir::new().expect("dir");
        let deep = dir.path().join("một").join("hai");
        std::fs::create_dir_all(&deep).expect("folders");
        for path in [
            dir.path().join("ảnh 0.png"),
            deep.join("Ảnh 1.png"),
            deep.join("x.txt"),
        ] {
            std::fs::write(path, "x").expect("file");
        }
        let run = |stop: bool| {
            let mut names = Vec::new();
            let query = Query::new("anh");
            look(
                dir.path().into(),
                &query,
                false,
                &AtomicBool::new(stop),
                |list| {
                    names.extend(list.into_iter().map(|i| i.name));
                },
            );
            names
        };
        assert_eq!(
            run(false),
            ["Ảnh 1.png"],
            "not the one that is already shown"
        );
        assert!(run(true).is_empty());
    }
}
