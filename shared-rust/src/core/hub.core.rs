use serde::{Deserialize, Serialize};

pub const DEFAULT_HUB_HOTKEY: &str = "Ctrl+Alt+Shift+R";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HubSettings {
    pub shell_mode_enabled: bool,
    pub emergency_hotkey: String,
    pub updates_enabled: bool,
    pub releases_repo: String,
}

impl Default for HubSettings {
    fn default() -> Self {
        Self {
            shell_mode_enabled: true,
            emergency_hotkey: DEFAULT_HUB_HOTKEY.to_string(),
            updates_enabled: false,
            releases_repo: String::new(),
        }
    }
}

impl HubSettings {
    pub fn sanitized(mut self) -> Self {
        self.releases_repo = self.releases_repo.trim().trim_end_matches('/').to_string();
        let hotkey = self.emergency_hotkey.trim();
        self.emergency_hotkey = if hotkey.is_empty() {
            DEFAULT_HUB_HOTKEY.to_string()
        } else {
            hotkey.to_string()
        };
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_in_place_of_the_taskbar_and_off_the_network() {
        let settings = HubSettings::default();
        assert!(settings.shell_mode_enabled);
        assert!(!settings.updates_enabled);
        assert!(settings.releases_repo.is_empty());
        assert_eq!(settings.emergency_hotkey, "Ctrl+Alt+Shift+R");
    }

    #[test]
    fn sanitizing_restores_a_blank_hotkey() {
        let settings = HubSettings {
            emergency_hotkey: "   ".to_string(),
            releases_repo: " https://github.com/o/r/ ".to_string(),
            ..HubSettings::default()
        }
        .sanitized();
        assert_eq!(settings.emergency_hotkey, DEFAULT_HUB_HOTKEY);
        assert_eq!(settings.releases_repo, "https://github.com/o/r");
    }
}
