use super::geometry::View;
use serde_json::Value;
use std::sync::OnceLock;
use winz_shared::{AppManifest, SettingValues};

pub const APP_ID: &str = "z-file";
pub const MANIFEST: &str = include_str!("../../../shared-rust/apps/z-file.json");

pub fn manifest() -> &'static AppManifest {
    static PARSED: OnceLock<AppManifest> = OnceLock::new();
    PARSED.get_or_init(|| {
        AppManifest::parse(MANIFEST).unwrap_or_else(|_| AppManifest {
            id: APP_ID.to_string(),
            name: "Z File".to_string(),
            description: String::new(),
            settings: Vec::new(),
        })
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub open_view: View,
    pub preview: bool,
    pub extensions: bool,
    pub hidden: bool,
    pub confirm: bool,
    pub single_click: bool,
    pub restore_tabs: bool,
}

impl Settings {
    pub fn from_values(values: &SettingValues) -> Self {
        let all = manifest().resolve(values);
        let on = |key: &str, other: bool| all.get(key).and_then(Value::as_bool).unwrap_or(other);
        let grid = all.get("openView").and_then(Value::as_str) == Some("grid");
        Self {
            open_view: if grid { View::Grid } else { View::List },
            preview: on("previewPane", true),
            extensions: on("showExtensions", true),
            hidden: on("showHidden", false),
            confirm: on("confirmDelete", true),
            single_click: on("singleClick", false),
            restore_tabs: on("restoreTabs", true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_setting_of_the_list_is_used() {
        assert_eq!(manifest().id, APP_ID);
        let plain = Settings::from_values(&SettingValues::new());
        for setting in &manifest().settings {
            let now = manifest().resolve(&SettingValues::new());
            let other = match now.get(&setting.key).and_then(Value::as_bool) {
                Some(on) => json!(!on),
                None => json!("grid"),
            };
            let mut values = SettingValues::new();
            values.insert(setting.key.clone(), other);
            assert_ne!(Settings::from_values(&values), plain, "{}", setting.key);
        }
    }
}
