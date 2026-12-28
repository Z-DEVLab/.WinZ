//! When the Windows taskbar may be hidden, and how it surely comes back.
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Hiding needs both ways back: a key that is really registered and a guard that is really alive.
pub fn may_hide(try_mode: bool, hotkey_registered: bool, guard_alive: bool) -> bool {
    !try_mode && hotkey_registered && guard_alive
}

pub trait Taskbar {
    fn auto_hides(&self) -> bool;
    fn set_auto_hide(&self, on: bool);
    fn visible(&self) -> bool;
    fn show(&self, on: bool);
    /// Windows keeps other windows off its place, although nothing is there.
    fn takes_room(&self) -> bool;
    fn give_room(&self);
}

/// How the taskbar was before it was hidden. The file stays until it is as before, so the guard,
/// `--restore` or the next start can finish what a crash left behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Before {
    auto_hide: bool,
}

pub struct Keeper<T: Taskbar> {
    pub taskbar: T,
    record: PathBuf,
}

impl<T: Taskbar> Keeper<T> {
    pub fn new(taskbar: T, record: PathBuf) -> Self {
        Self { taskbar, record }
    }

    fn before(&self) -> Option<Before> {
        serde_json::from_str(&fs::read_to_string(&self.record).ok()?).ok()
    }

    pub fn hidden(&self) -> bool {
        self.record.exists()
    }

    /// Writes down how things are first; without that nothing is hidden.
    pub fn hide(&self) -> std::io::Result<()> {
        if !self.hidden() {
            let before = Before {
                auto_hide: self.taskbar.auto_hides(),
            };
            if let Some(dir) = self.record.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(&self.record, serde_json::to_string(&before)?)?;
        }
        self.taskbar.set_auto_hide(true);
        self.taskbar.show(false);
        Ok(())
    }

    /// Windows shows the taskbar again now and then, for example after a change of screens.
    pub fn keep_hidden(&self) {
        if !self.hidden() {
            return;
        }
        if !self.taskbar.auto_hides() {
            self.taskbar.set_auto_hide(true);
        }
        if self.taskbar.visible() {
            self.taskbar.show(false);
        }
        if self.taskbar.takes_room() {
            self.taskbar.give_room();
        }
    }

    pub fn restore(&self) {
        self.taskbar.show(true);
        if self.hidden() {
            let auto_hide = self.before().is_some_and(|before| before.auto_hide);
            self.taskbar.set_auto_hide(auto_hide);
            self.taskbar.show(true);
            let _ = fs::remove_file(&self.record);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use tempfile::TempDir;

    struct Fake {
        auto_hide: Cell<bool>,
        visible: Cell<bool>,
        takes_room: Cell<bool>,
    }

    impl Taskbar for &Fake {
        fn auto_hides(&self) -> bool {
            self.auto_hide.get()
        }
        fn set_auto_hide(&self, on: bool) {
            self.auto_hide.set(on);
        }
        fn visible(&self) -> bool {
            self.visible.get()
        }
        fn show(&self, on: bool) {
            self.visible.set(on);
        }
        fn takes_room(&self) -> bool {
            self.takes_room.get()
        }
        fn give_room(&self) {
            self.takes_room.set(false);
        }
    }

    fn fake(auto_hide: bool) -> Fake {
        Fake {
            auto_hide: Cell::new(auto_hide),
            visible: Cell::new(true),
            takes_room: Cell::new(false),
        }
    }

    #[test]
    fn never_hides_without_both_ways_back() {
        assert!(may_hide(false, true, true));
        for (try_mode, key, guard) in [
            (true, true, true),
            (false, false, true),
            (false, true, false),
            (false, false, false),
        ] {
            assert!(!may_hide(try_mode, key, guard));
        }
    }

    #[test]
    fn gives_the_taskbar_back_as_it_was() {
        for auto_hide in [false, true] {
            let (dir, bar) = (TempDir::new().expect("dir"), fake(auto_hide));
            let keeper = Keeper::new(&bar, dir.path().join("z-bar").join("taskbar.json"));
            keeper.hide().expect("hidden");
            assert!(!bar.visible.get() && bar.auto_hide.get());
            keeper.restore();
            assert!(bar.visible.get() && !keeper.hidden());
            assert_eq!(bar.auto_hide.get(), auto_hide);
        }
    }

    #[test]
    fn a_start_after_a_crash_remembers_the_first_state() {
        let (dir, bar) = (TempDir::new().expect("dir"), fake(false));
        let record = dir.path().join("taskbar.json");
        Keeper::new(&bar, record.clone()).hide().expect("hidden");
        let next = Keeper::new(&bar, record);
        next.hide().expect("hidden again");
        next.restore();
        assert!(bar.visible.get() && !bar.auto_hide.get());
    }

    #[test]
    fn a_damaged_record_still_brings_the_taskbar_back() {
        let (dir, bar) = (TempDir::new().expect("dir"), fake(true));
        bar.visible.set(false);
        let record = dir.path().join("taskbar.json");
        fs::write(&record, "{ broken").expect("record");
        let keeper = Keeper::new(&bar, record);
        keeper.restore();
        assert!(bar.visible.get() && !bar.auto_hide.get() && !keeper.hidden());
    }

    #[test]
    fn restoring_an_untouched_taskbar_changes_nothing() {
        let (dir, bar) = (TempDir::new().expect("dir"), fake(true));
        Keeper::new(&bar, dir.path().join("taskbar.json")).restore();
        assert!(bar.visible.get() && bar.auto_hide.get());
    }

    #[test]
    fn hides_it_again_when_windows_shows_it() {
        let (dir, bar) = (TempDir::new().expect("dir"), fake(false));
        let keeper = Keeper::new(&bar, dir.path().join("taskbar.json"));
        keeper.keep_hidden();
        assert!(bar.visible.get(), "only after it was hidden on purpose");
        keeper.hide().expect("hidden");
        bar.visible.set(true);
        keeper.keep_hidden();
        assert!(!bar.visible.get());
    }

    #[test]
    fn other_windows_get_the_whole_screen_back() {
        let (dir, bar) = (TempDir::new().expect("dir"), fake(false));
        let keeper = Keeper::new(&bar, dir.path().join("taskbar.json"));
        bar.takes_room.set(true);
        keeper.keep_hidden();
        assert!(bar.takes_room.get(), "only after it was hidden on purpose");
        keeper.hide().expect("hidden");
        bar.auto_hide.set(false);
        keeper.keep_hidden();
        assert!(bar.auto_hide.get() && !bar.takes_room.get());
    }

    #[test]
    fn nothing_is_hidden_when_the_state_cannot_be_written() {
        let (dir, bar) = (TempDir::new().expect("dir"), fake(false));
        fs::write(dir.path().join("file"), "x").expect("file");
        let keeper = Keeper::new(&bar, dir.path().join("file").join("taskbar.json"));
        assert!(keeper.hide().is_err());
        assert!(bar.visible.get() && !bar.auto_hide.get());
    }
}
