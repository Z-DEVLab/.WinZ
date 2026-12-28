//! What the last changes were, so they can be taken back.
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub enum Undo {
    /// Files that did not exist before.
    Made(Vec<PathBuf>),
    /// From where to where.
    Moved(Vec<(PathBuf, PathBuf)>),
    /// What they are called inside the Recycle Bin.
    Deleted(Vec<PathBuf>),
}

impl Undo {
    /// `None` when there is nothing to take back.
    pub fn of(self) -> Option<Self> {
        let empty = match &self {
            Undo::Made(list) | Undo::Deleted(list) => list.is_empty(),
            Undo::Moved(list) => list.is_empty(),
        };
        (!empty).then_some(self)
    }
    pub fn count(&self) -> usize {
        match self {
            Undo::Made(list) | Undo::Deleted(list) => list.len(),
            Undo::Moved(list) => list.len(),
        }
    }
}

const KEPT: usize = 30;

#[derive(Debug, Default)]
pub struct History(Vec<(u64, Undo)>);

impl History {
    /// `job` is the work that did it.
    pub fn push(&mut self, job: u64, undo: Undo) {
        if self.0.len() == KEPT {
            self.0.remove(0);
        }
        self.0.push((job, undo));
    }
    pub fn take_last(&mut self) -> Option<Undo> {
        self.0.pop().map(|(_, undo)| undo)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// The button on the message about that work.
    pub fn take(&mut self, job: u64) -> Option<Undo> {
        let at = self.0.iter().position(|(id, _)| *id == job)?;
        Some(self.0.remove(at).1)
    }
    pub fn has(&self, job: u64) -> bool {
        self.0.iter().any(|(id, _)| *id == job)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_change_is_taken_back_once() {
        let made = |name: &str| Undo::Made(vec![name.into()]);
        let mut all = History::default();
        all.push(1, made("a"));
        all.push(2, made("b"));
        all.push(3, made("c"));
        assert_eq!(all.take(2), Some(made("b")));
        assert!(!all.has(2) && all.has(3));
        assert_eq!(all.take(2), None);
        assert_eq!(all.take_last(), Some(made("c")));
        assert!(!all.is_empty());
        assert_eq!(all.take_last(), Some(made("a")));
        assert!(all.is_empty());
        assert_eq!(all.take_last(), None);
        assert_eq!(Undo::Moved(Vec::new()).of(), None);
    }
}
