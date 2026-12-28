//! What Z Bar remembers on its own: pins and places. Settings live in `settings.json`.
use super::layout::Spots;
use super::start::Start;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use winz_shared::AppearanceConfig;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Saved {
    pub spots: Spots,
    pub bar_pins: Vec<String>,
    #[serde(flatten)]
    pub start: Start,
    /// The dark look that comes back when light is switched off.
    pub dark: Option<AppearanceConfig>,
}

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
}

/// Add the key, or take it out when it is there.
pub fn toggle(list: &mut Vec<String>, key: &str) {
    let before = list.len();
    list.retain(|item| !item.eq_ignore_ascii_case(key));
    if list.len() == before {
        list.push(key.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::bar::Edge;
    use crate::core::layout::{PillId, Spot};
    use tempfile::TempDir;

    #[test]
    fn comes_back_as_it_was_saved() {
        let dir = TempDir::new().expect("dir");
        let path = dir.path().join("z-bar").join("state.json");
        assert_eq!(Saved::load(&path), Saved::default());
        let saved = Saved {
            spots: Spots::from([(
                PillId::Usage,
                Spot {
                    edge: Edge::Left,
                    x: 0.0,
                    y: 0.25,
                },
            )]),
            bar_pins: vec!["Chrome".into()],
            start: {
                let mut start = Start::default();
                start.new_folder("Work", Some("Chrome"));
                start.tag_mut("Chrome").text = "NEW".into();
                start
            },
            dark: Some(AppearanceConfig::default()),
        };
        saved.save(&path).expect("saved");
        assert_eq!(Saved::load(&path), saved);
        fs::write(&path, "{ broken").expect("broken");
        assert_eq!(Saved::load(&path), Saved::default());
    }

    #[test]
    fn reads_the_pins_of_the_first_version() {
        let old = r#"{"barPins": ["a"], "startPins": ["Chrome", "Paint"], "dark": null}"#;
        let saved: Saved = serde_json::from_str(old).expect("old file");
        assert_eq!(saved.start.pins(), ["Chrome", "Paint"]);
        assert_eq!(saved.bar_pins, ["a"]);
        assert!(!saved.start.hide_all_apps && saved.start.folders.is_empty());
    }

    #[test]
    fn a_second_toggle_unpins() {
        let mut list = vec!["A".to_string()];
        toggle(&mut list, "b");
        assert_eq!(list, ["A", "b"]);
        toggle(&mut list, "a");
        assert_eq!(list, ["b"]);
    }
}
