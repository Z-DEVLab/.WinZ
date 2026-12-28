//! What Z File remembers on its own: tabs, pins and how folders were looked at. Settings live in `settings.json`.
use super::geometry::View;
use super::item::Sort;
use super::place::same;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Habit {
    pub view: View,
    pub sort: Sort,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Window {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub maximized: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Saved {
    pub tabs: Vec<String>,
    pub tab: usize,
    pub pins: Vec<PathBuf>,
    pub habits: BTreeMap<String, Habit>,
    pub window: Option<Window>,
}

const HABITS: usize = 400;

impl Saved {
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, serde_json::to_string_pretty(self)?)?;
        fs::rename(&temp, path)
    }

    pub fn pinned(&self, path: &Path) -> bool {
        self.pins.iter().any(|pin| same(pin, path))
    }
    pub fn pin(&mut self, path: &Path) {
        if self.pinned(path) {
            self.pins.retain(|pin| !same(pin, path));
        } else {
            self.pins.push(path.to_path_buf());
        }
    }
    pub fn habit(&self, place: &str) -> Option<Habit> {
        self.habits.get(&place.to_lowercase()).copied()
    }
    /// Only folders that differ from the usual are remembered.
    pub fn learn(&mut self, place: &str, habit: Habit, usual: Habit) {
        let key = place.to_lowercase();
        if habit == usual {
            self.habits.remove(&key);
        } else if self.habits.len() < HABITS || self.habits.contains_key(&key) {
            self.habits.insert(key, habit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::item::SortKey;
    use tempfile::TempDir;

    #[test]
    fn comes_back_as_it_was_saved() {
        let dir = TempDir::new().expect("dir");
        let path = dir.path().join("z-file").join("state.json");
        assert_eq!(Saved::load(&path), Saved::default());
        let usual = Habit {
            view: View::List,
            sort: Sort::default(),
        };
        let grid = Habit {
            view: View::Grid,
            sort: Sort {
                key: SortKey::Size,
                down: true,
            },
        };
        let mut saved = Saved {
            tabs: vec!["home:".into()],
            ..Saved::default()
        };
        saved.pin(Path::new(r"D:\Test"));
        saved.learn(r"D:\Test", grid, usual);
        saved.save(&path).expect("save");
        let back = Saved::load(&path);
        assert_eq!(back, saved);
        assert_eq!(back.habit(r"d:\test"), Some(grid));
        fs::write(&path, "{ broken").expect("write");
        assert_eq!(Saved::load(&path), Saved::default());
    }

    #[test]
    fn pins_and_habits_can_be_taken_back() {
        let mut saved = Saved::default();
        saved.pin(Path::new(r"D:\Test"));
        assert!(saved.pinned(Path::new(r"d:\test\")));
        saved.pin(Path::new(r"d:\test"));
        assert!(saved.pins.is_empty());
        let usual = Habit {
            view: View::List,
            sort: Sort::default(),
        };
        saved.learn(
            "x",
            Habit {
                view: View::Grid,
                ..usual
            },
            usual,
        );
        saved.learn("X", usual, usual);
        assert!(saved.habits.is_empty());
    }
}
