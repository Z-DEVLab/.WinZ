//! What the user has put on Start: pinned apps, folders of apps, and small coloured tags.
use serde::{Deserialize, Serialize};
use smooth_shapes::Rect;
use std::collections::BTreeMap;

pub const NAME_ROOM: usize = 24;
pub const TAG_ROOM: usize = 10;
/// How many colours a tag or a folder can have; the first one is the accent of the theme.
pub const COLORS: usize = 8;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tag {
    pub text: String,
    pub color: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Folder {
    pub id: u32,
    pub name: String,
    /// The key of an icon; empty shows the apps inside.
    pub icon: String,
    pub color: usize,
    pub apps: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Start {
    /// Ids of apps and "folder:<id>". `None` until the user changes something.
    #[serde(rename = "startPins")]
    pub pins: Option<Vec<String>>,
    pub folders: Vec<Folder>,
    /// By the id of the app or "folder:<id>".
    pub tags: BTreeMap<String, Tag>,
    pub hide_all_apps: bool,
}

pub fn folder_key(id: u32) -> String {
    format!("folder:{id}")
}

pub fn folder_id(key: &str) -> Option<u32> {
    key.strip_prefix("folder:")?.parse().ok()
}

/// Where something that is dragged over the pinned tiles would go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Drop {
    /// Into this folder, or together with this app into a new one.
    Onto(String),
    /// Among the pinned things, before the one that is there now.
    At(usize),
}

/// `tiles` in their order. The middle of a tile takes things in, its sides make room beside it.
pub fn aim(tiles: &[(String, Rect)], key: &str, (x, y): (f32, f32)) -> Option<Drop> {
    const SLACK: f32 = 6.0;
    let hit = tiles
        .iter()
        .position(|(_, r)| r.inset(-SLACK, -SLACK).contains(x, y));
    let Some(i) = hit else {
        // The empty rest of the last line.
        let (_, last) = tiles.last()?;
        let behind = x > last.right() && y >= last.y && y <= last.bottom();
        return behind.then_some(Drop::At(tiles.len()));
    };
    let (under, r) = &tiles[i];
    let along = (x - r.x) / r.w;
    if same(under, key) {
        return None;
    }
    if folder_id(key).is_none() && (0.22..=0.78).contains(&along) {
        return Some(Drop::Onto(under.clone()));
    }
    Some(Drop::At(if along < 0.5 { i } else { i + 1 }))
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

impl Start {
    pub fn pins(&self) -> &[String] {
        self.pins.as_deref().unwrap_or_default()
    }

    fn pins_mut(&mut self) -> &mut Vec<String> {
        self.pins.get_or_insert_with(Vec::new)
    }

    pub fn pinned(&self, key: &str) -> bool {
        self.pins().iter().any(|pin| same(pin, key))
    }

    pub fn folder(&self, id: u32) -> Option<&Folder> {
        self.folders.iter().find(|folder| folder.id == id)
    }

    pub fn folder_mut(&mut self, id: u32) -> Option<&mut Folder> {
        self.folders.iter_mut().find(|folder| folder.id == id)
    }

    pub fn home_of(&self, app: &str) -> Option<u32> {
        self.folders
            .iter()
            .find(|folder| folder.apps.iter().any(|id| same(id, app)))
            .map(|folder| folder.id)
    }

    pub fn toggle_pin(&mut self, app: &str) {
        super::saved::toggle(self.pins_mut(), app);
    }

    /// A folder stands where its first app was pinned, or else at the end.
    pub fn new_folder(&mut self, name: &str, app: Option<&str>) -> u32 {
        let id = self.folders.iter().map(|f| f.id).max().unwrap_or(0) + 1;
        let at = app.and_then(|app| self.pins().iter().position(|pin| same(pin, app)));
        self.folders.push(Folder {
            id,
            name: name.to_string(),
            ..Folder::default()
        });
        let pins = self.pins_mut();
        pins.insert(at.unwrap_or(pins.len()), folder_key(id));
        if let Some(app) = app {
            self.put_in(app, id);
        }
        id
    }

    /// An app is at one place only.
    pub fn put_in(&mut self, app: &str, id: u32) {
        if self.folder(id).is_none() {
            return;
        }
        self.pins_mut().retain(|pin| !same(pin, app));
        for folder in &mut self.folders {
            folder.apps.retain(|other| !same(other, app));
            if folder.id == id {
                folder.apps.push(app.to_string());
            }
        }
    }

    /// Back to the pinned apps, right behind its folder.
    pub fn take_out(&mut self, app: &str) {
        let Some(id) = self.home_of(app) else { return };
        if let Some(folder) = self.folder_mut(id) {
            folder.apps.retain(|other| !same(other, app));
        }
        let key = folder_key(id);
        let pins = self.pins_mut();
        let at = pins.iter().position(|pin| *pin == key);
        pins.insert(at.map_or(pins.len(), |at| at + 1), app.to_string());
    }

    pub fn drop_at(&mut self, key: &str, to: &Drop) {
        match to {
            Drop::Onto(under) => match folder_id(under) {
                Some(id) => self.put_in(key, id),
                None => {
                    let id = self.new_folder("", Some(under));
                    self.put_in(key, id);
                }
            },
            Drop::At(at) => {
                for folder in &mut self.folders {
                    folder.apps.retain(|app| !same(app, key));
                }
                let pins = self.pins_mut();
                let before = pins.iter().take(*at).filter(|pin| same(pin, key)).count();
                pins.retain(|pin| !same(pin, key));
                let at = (at - before).min(pins.len());
                pins.insert(at, key.to_string());
            }
        }
    }

    /// The apps inside stay pinned, where the folder was.
    pub fn remove_folder(&mut self, id: u32) {
        let Some(at) = self.folders.iter().position(|folder| folder.id == id) else {
            return;
        };
        let folder = self.folders.remove(at);
        let key = folder_key(id);
        self.tags.remove(&key);
        let pins = self.pins_mut();
        let at = pins.iter().position(|pin| *pin == key);
        let at = at.unwrap_or(pins.len());
        pins.retain(|pin| *pin != key);
        let at = at.min(pins.len());
        pins.splice(at..at, folder.apps);
    }

    pub fn shift(&mut self, key: &str, by: isize) {
        let pins = self.pins_mut();
        if let Some(at) = pins.iter().position(|pin| same(pin, key)) {
            let to = at.saturating_add_signed(by).min(pins.len() - 1);
            let pin = pins.remove(at);
            pins.insert(to, pin);
        }
    }

    /// A tag without words is no tag, but keeps its colour while it is being typed.
    pub fn tag(&self, key: &str) -> Option<&Tag> {
        self.tags
            .iter()
            .find(|(id, _)| same(id, key))
            .map(|(_, tag)| tag)
    }

    pub fn tag_mut(&mut self, key: &str) -> &mut Tag {
        let known = self.tags.keys().find(|id| same(id, key)).cloned();
        self.tags
            .entry(known.unwrap_or_else(|| key.to_string()))
            .or_default()
    }

    /// What is written to disk.
    pub fn tidy(&self) -> Start {
        let mut out = self.clone();
        out.tags.retain(|_, tag| !tag.text.trim().is_empty());
        for tag in out.tags.values_mut() {
            tag.color = tag.color.min(COLORS - 1);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_shapes::rect;

    fn start(pins: &[&str]) -> Start {
        Start {
            pins: Some(pins.iter().map(|pin| pin.to_string()).collect()),
            ..Start::default()
        }
    }

    #[test]
    fn the_middle_of_a_tile_takes_in_and_its_sides_make_room() {
        let tiles: Vec<(String, Rect)> = ["a", "b", "folder:1"]
            .into_iter()
            .enumerate()
            .map(|(i, key)| (key.to_string(), rect(i as f32 * 110.0, 0.0, 100.0, 80.0)))
            .collect();
        let at = |key: &str, x: f32| aim(&tiles, key, (x, 40.0));
        assert_eq!(at("a", 160.0), Some(Drop::Onto("b".into())));
        assert_eq!(at("a", 270.0), Some(Drop::Onto("folder:1".into())));
        assert_eq!(at("a", 115.0), Some(Drop::At(1)));
        assert_eq!(at("a", 205.0), Some(Drop::At(2)));
        assert_eq!(at("a", 50.0), None, "onto itself");
        assert_eq!(at("folder:1", 150.0), Some(Drop::At(1)), "no nesting");
        assert_eq!(at("a", 400.0), Some(Drop::At(3)));
        assert_eq!(aim(&tiles, "a", (50.0, 300.0)), None);
        assert_eq!(aim(&[], "a", (50.0, 40.0)), None);
    }

    #[test]
    fn dropped_things_end_up_where_they_were_let_go() {
        let mut s = start(&["a", "b", "c"]);
        s.drop_at("a", &Drop::At(2));
        assert_eq!(s.pins(), ["b", "a", "c"]);
        s.drop_at("c", &Drop::At(0));
        assert_eq!(s.pins(), ["c", "b", "a"]);
        s.drop_at("new", &Drop::At(3));
        assert_eq!(s.pins(), ["c", "b", "a", "new"]);
        s.drop_at("a", &Drop::Onto("b".into()));
        assert_eq!(s.pins(), ["c", "folder:1", "new"]);
        assert_eq!(s.folders[0].apps, ["b", "a"]);
        s.drop_at("new", &Drop::Onto("folder:1".into()));
        assert_eq!(s.folders[0].apps, ["b", "a", "new"]);
        s.drop_at("b", &Drop::At(0));
        assert_eq!(s.pins(), ["b", "c", "folder:1"]);
        assert_eq!(s.folders[0].apps, ["a", "new"]);
    }

    #[test]
    fn a_folder_takes_the_place_of_its_first_app() {
        let mut start = start(&["a", "b", "c"]);
        let id = start.new_folder("Work", Some("B"));
        assert_eq!(start.pins(), ["a", "folder:1", "c"]);
        start.put_in("c", id);
        assert_eq!(start.pins(), ["a", "folder:1"]);
        assert_eq!(start.folder(id).map(|f| f.apps.len()), Some(2));
        assert_eq!(start.home_of("C"), Some(id));
    }

    #[test]
    fn an_app_is_in_one_folder_only() {
        let mut start = start(&["a"]);
        let first = start.new_folder("One", Some("a"));
        let second = start.new_folder("Two", None);
        start.put_in("a", second);
        assert!(start.folder(first).expect("first").apps.is_empty());
        assert_eq!(start.home_of("a"), Some(second));
        start.put_in("a", 99);
        assert_eq!(start.home_of("a"), Some(second), "no such folder");
    }

    #[test]
    fn no_app_is_lost_with_its_folder() {
        let mut start = start(&["x", "a", "b", "y"]);
        let id = start.new_folder("Work", Some("a"));
        start.put_in("b", id);
        start.tag_mut(&folder_key(id)).text = "NEW".into();
        start.take_out("a");
        assert_eq!(start.pins(), ["x", "folder:1", "a", "y"]);
        start.put_in("a", id);
        start.remove_folder(id);
        assert_eq!(start.pins(), ["x", "b", "a", "y"]);
        assert!(start.folders.is_empty() && start.tags.is_empty());
    }

    #[test]
    fn pins_move_but_not_past_the_ends() {
        let mut start = start(&["a", "b", "c"]);
        start.shift("a", 1);
        assert_eq!(start.pins(), ["b", "a", "c"]);
        start.shift("c", 5);
        start.shift("b", -1);
        assert_eq!(start.pins(), ["b", "a", "c"]);
    }

    #[test]
    fn a_tag_without_words_is_not_kept() {
        let mut start = start(&[]);
        start.tag_mut("App").text = "HOT".into();
        start.tag_mut("app").color = 99;
        start.tag_mut("other").color = 2;
        assert_eq!(start.tags.len(), 2, "names of apps ignore case");
        let kept = start.tidy();
        assert_eq!(kept.tags.len(), 1);
        assert_eq!(kept.tag("APP").map(|tag| tag.color), Some(COLORS - 1));
    }

    #[test]
    fn folders_have_ids_that_are_not_used_twice() {
        let mut start = start(&[]);
        let first = start.new_folder("1", None);
        let second = start.new_folder("2", None);
        start.remove_folder(first);
        assert_ne!(start.new_folder("3", None), second);
        assert_eq!(folder_id("folder:12"), Some(12));
        assert_eq!(folder_id("Chrome"), None);
    }
}
