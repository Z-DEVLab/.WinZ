use crate::core::config::AppearanceConfig;
use crate::core::error::{WinZError, WinZResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const APP_MANIFEST_FILE: &str = "app.json";

/// Z Bar puts a window in front of the Windows taskbar that apps take for the real one, to hear of
/// their tray icons. This property tells it apart, for whoever wants the taskbar itself.
pub const TRAY_MARK: &str = "WinZ.Tray";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingOption {
    pub value: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum SettingKind {
    Switch {
        default: bool,
    },
    Choice {
        default: String,
        options: Vec<SettingOption>,
    },
    Multi {
        default: Vec<String>,
        min: usize,
        options: Vec<SettingOption>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSetting {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub hint: String,
    #[serde(flatten)]
    pub kind: SettingKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppManifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub settings: Vec<AppSetting>,
}

pub type SettingValues = BTreeMap<String, Value>;

/// `%APPDATA%\WinZ\<app>\settings.json`, written by Z Hub and by the app itself.
/// An app without an appearance of its own follows the shared one: that is Sync Theme.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub own_appearance: Option<AppearanceConfig>,
    pub values: SettingValues,
}

impl AppSettings {
    pub fn sanitized(mut self) -> Self {
        self.own_appearance = self.own_appearance.map(AppearanceConfig::sanitized);
        self
    }
}

impl SettingKind {
    fn accept(&self, value: &Value) -> Option<Value> {
        match self {
            SettingKind::Switch { .. } => value.as_bool().map(Value::from),
            SettingKind::Choice { options, .. } => {
                let wanted = value.as_str()?;
                has_option(options, wanted).then(|| Value::from(wanted))
            }
            SettingKind::Multi { min, options, .. } => {
                let wanted = value
                    .as_array()?
                    .iter()
                    .map(Value::as_str)
                    .collect::<Option<BTreeSet<_>>>()?;
                if !wanted.iter().all(|item| has_option(options, item)) || wanted.len() < *min {
                    return None;
                }
                Some(
                    options
                        .iter()
                        .map(|option| option.value.as_str())
                        .filter(|item| wanted.contains(item))
                        .collect(),
                )
            }
        }
    }

    fn default_value(&self) -> Value {
        match self {
            SettingKind::Switch { default } => Value::from(*default),
            SettingKind::Choice { default, .. } => Value::from(default.as_str()),
            SettingKind::Multi { default, .. } => Value::from(default.clone()),
        }
    }
}

fn has_option(options: &[SettingOption], wanted: &str) -> bool {
    options.iter().any(|option| option.value == wanted)
}

impl AppManifest {
    pub fn parse(raw: &str) -> WinZResult<Self> {
        let manifest: Self = serde_json::from_str(raw.trim_start_matches('\u{feff}'))?;
        manifest.validate()?;
        Ok(manifest)
    }

    fn validate(&self) -> WinZResult<()> {
        let bad = |what: String| Err(WinZError::InvalidArgument(what));
        if !is_app_id(&self.id) || self.name.trim().is_empty() {
            return bad(format!("\"{}\" is not a usable app id or name", self.id));
        }
        let mut keys = BTreeSet::new();
        for setting in &self.settings {
            if setting.key.trim().is_empty() || !keys.insert(setting.key.as_str()) {
                return bad(format!("setting \"{}\" is declared twice", setting.key));
            }
            if setting.kind.accept(&setting.kind.default_value()).is_none() {
                return bad(format!(
                    "setting \"{}\" has a default it does not allow",
                    setting.key
                ));
            }
        }
        Ok(())
    }

    pub fn accept(&self, key: &str, value: &Value) -> WinZResult<Value> {
        self.settings
            .iter()
            .find(|setting| setting.key == key)
            .and_then(|setting| setting.kind.accept(value))
            .ok_or_else(|| {
                WinZError::InvalidArgument(format!("{} does not accept this {key}", self.name))
            })
    }

    pub fn resolve(&self, stored: &SettingValues) -> SettingValues {
        self.settings
            .iter()
            .map(|setting| {
                let value = stored
                    .get(&setting.key)
                    .and_then(|value| setting.kind.accept(value))
                    .unwrap_or_else(|| setting.kind.default_value());
                (setting.key.clone(), value)
            })
            .collect()
    }
}

pub fn is_app_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const BUILT_IN: [&str; 2] = [
        include_str!("../../apps/z-bar.json"),
        include_str!("../../apps/z-file.json"),
    ];

    fn z_bar() -> AppManifest {
        AppManifest::parse(BUILT_IN[0]).expect("z-bar manifest")
    }

    #[test]
    fn built_in_manifests_are_valid() {
        for raw in BUILT_IN {
            AppManifest::parse(raw).expect("valid manifest");
        }
    }

    #[test]
    fn weather_and_other_optional_behaviour_start_off() {
        let values = z_bar().resolve(&SettingValues::new());
        for key in ["weather", "autoHide", "lockPosition"] {
            assert_eq!(values[key], json!(false), "{key}");
        }
        assert_eq!(values["startMark"], json!("fold"));
        assert_eq!(values["usage"], json!(["cpu", "ram"]));
    }

    #[test]
    fn unusable_values_fall_back_to_their_default_one_by_one() {
        let stored = SettingValues::from([
            ("edge".to_string(), json!("diagonal")),
            ("usage".to_string(), json!([])),
            ("windowTitle".to_string(), json!("yes")),
            ("size".to_string(), json!("roomy")),
        ]);
        let values = z_bar().resolve(&stored);
        assert_eq!(values["edge"], json!("bottom"));
        assert_eq!(values["usage"], json!(["cpu", "ram"]));
        assert_eq!(values["windowTitle"], json!(true));
        assert_eq!(values["size"], json!("roomy"));
    }

    #[test]
    fn accepts_only_values_the_app_declared() {
        let manifest = z_bar();
        assert!(manifest.accept("edge", &json!("left")).is_ok());
        assert_eq!(
            manifest
                .accept("usage", &json!(["net", "cpu", "net"]))
                .expect("usage"),
            json!(["cpu", "net"]),
            "stored once and in the declared order"
        );
        for (key, value) in [
            ("edge", json!("middle")),
            ("edge", json!(3)),
            ("usage", json!([])),
            ("usage", json!(["disk"])),
            ("weather", json!("on")),
            ("unknown", json!(true)),
        ] {
            assert!(manifest.accept(key, &value).is_err(), "{key} {value}");
        }
    }

    #[test]
    fn rejects_manifests_that_contradict_themselves() {
        let one = |setting: Value| json!({"id": "z-x", "name": "Z X", "settings": [setting]});
        for bad in [
            json!({"id": "../x", "name": "X", "settings": []}),
            json!({"id": "z-x", "name": " ", "settings": []}),
            one(json!({"key": "a", "label": "A", "type": "choice", "default": "b", "options": []})),
            one(
                json!({"key": "a", "label": "A", "type": "multi", "min": 2, "default": ["x"],
                "options": [{"value": "x", "label": "X"}]}),
            ),
            json!({"id": "z-x", "name": "X", "settings": [
                {"key": "a", "label": "A", "type": "switch", "default": true},
                {"key": "a", "label": "B", "type": "switch", "default": true}]}),
        ] {
            assert!(AppManifest::parse(&bad.to_string()).is_err(), "{bad}");
        }
    }
}
