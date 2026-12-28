use crate::core::app::{AppManifest, AppSettings};
use crate::core::error::{WinZError, WinZResult};
use crate::core::hub::HubSettings;
use crate::core::locale::GeneralSettings;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GlassStyle {
    #[default]
    #[serde(alias = "blur")]
    Soft,
    #[serde(alias = "acrylic")]
    Flat,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppearanceConfig {
    pub theme: ThemeMode,
    pub theme_preset: String,
    #[serde(alias = "backdropStyle")]
    pub glass_style: GlassStyle,
    pub tint_color: String,
    pub accent_color: String,
    pub gradient_enabled: bool,
    pub gradient_color: String,
    pub glow_enabled: bool,
    pub glow_intensity: u8,
    pub glass_opacity: f32,
    pub blur_radius: u16,
    pub island_radius: u16,
    pub icon_size: u16,
    pub font_family: String,
    pub reduce_motion: bool,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            theme_preset: "emerald".to_string(),
            glass_style: GlassStyle::Soft,
            tint_color: "#071b18".to_string(),
            accent_color: "#34d399".to_string(),
            gradient_enabled: true,
            gradient_color: "#5eead4".to_string(),
            glow_enabled: true,
            glow_intensity: 62,
            glass_opacity: 0.41,
            blur_radius: 22,
            island_radius: 17,
            icon_size: 22,
            font_family: "Segoe UI Variable, Segoe UI, system-ui, sans-serif".to_string(),
            reduce_motion: false,
        }
    }
}

impl AppearanceConfig {
    pub fn sanitized(mut self) -> Self {
        let defaults = Self::default();
        self.glass_opacity = self.glass_opacity.clamp(0.22, 0.72);
        self.blur_radius = self.blur_radius.clamp(12, 40);
        self.island_radius = self.island_radius.clamp(16, 18);
        self.icon_size = self.icon_size.clamp(18, 26);
        self.glow_intensity = self.glow_intensity.clamp(0, 100);
        if self.theme_preset.trim().is_empty() {
            self.theme_preset = defaults.theme_preset;
        }
        if !is_valid_hex_color(&self.tint_color) {
            self.tint_color = defaults.tint_color;
        }
        if !is_valid_hex_color(&self.accent_color) {
            self.accent_color = defaults.accent_color;
        }
        if !is_valid_hex_color(&self.gradient_color) {
            self.gradient_color = defaults.gradient_color;
        }
        if self.font_family.trim().is_empty() {
            self.font_family = defaults.font_family;
        }
        self
    }
}

fn is_valid_hex_color(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.len() == 7
        && trimmed.starts_with('#')
        && trimmed.as_bytes()[1..]
            .iter()
            .all(|b| b.is_ascii_hexdigit())
}

#[derive(Debug, Clone)]
pub struct ConfigStore {
    root_dir: PathBuf,
}

impl ConfigStore {
    pub fn for_current_user() -> WinZResult<Self> {
        let base = dirs::config_dir().ok_or(WinZError::ConfigDirUnavailable)?;
        Ok(Self::with_root(base.join("WinZ")))
    }

    pub fn with_root(root_dir: PathBuf) -> Self {
        Self { root_dir }
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    pub fn appearance_path(&self) -> PathBuf {
        self.root_dir.join("shared").join("appearance.json")
    }

    pub fn app_settings_path(&self, app_id: &str) -> PathBuf {
        self.root_dir.join(app_id).join("settings.json")
    }

    pub fn hub_path(&self) -> PathBuf {
        self.root_dir.join("z-hub").join("config.json")
    }

    pub fn ensure_dirs(&self) -> WinZResult<()> {
        fs::create_dir_all(self.root_dir.join("shared"))?;
        Ok(())
    }

    pub fn load_appearance(&self) -> AppearanceConfig {
        self.load_or_default::<AppearanceConfig>(&self.appearance_path())
            .sanitized()
    }

    pub fn save_appearance(&self, config: &AppearanceConfig) -> WinZResult<AppearanceConfig> {
        let clean = config.clone().sanitized();
        self.write_atomic(&self.appearance_path(), &clean)?;
        Ok(clean)
    }

    pub fn load_app(&self, app_id: &str) -> AppSettings {
        self.load_or_default::<AppSettings>(&self.app_settings_path(app_id))
            .sanitized()
    }

    fn load_app_for_update(&self, app_id: &str) -> WinZResult<AppSettings> {
        let path = self.app_settings_path(app_id);
        match fs::read_to_string(&path) {
            Ok(raw) => Ok(parse_or_default::<AppSettings>(&path, &raw).sanitized()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(AppSettings::default()),
            Err(err) => Err(err.into()),
        }
    }

    pub fn save_app_value(
        &self,
        manifest: &AppManifest,
        key: &str,
        value: &Value,
    ) -> WinZResult<AppSettings> {
        let value = manifest.accept(key, value)?;
        let mut settings = self.load_app_for_update(&manifest.id)?;
        settings.values.insert(key.to_string(), value);
        self.write_atomic(&self.app_settings_path(&manifest.id), &settings)?;
        Ok(settings)
    }

    pub fn save_app_appearance(
        &self,
        app_id: &str,
        own: Option<&AppearanceConfig>,
    ) -> WinZResult<AppSettings> {
        let mut settings = self.load_app_for_update(app_id)?;
        settings.own_appearance = own.cloned().map(AppearanceConfig::sanitized);
        self.write_atomic(&self.app_settings_path(app_id), &settings)?;
        Ok(settings)
    }

    /// The look an app has to show: its own one, or the shared one while Sync Theme is on.
    pub fn look_of(&self, app_id: &str) -> AppearanceConfig {
        self.load_app(app_id)
            .own_appearance
            .unwrap_or_else(|| self.load_appearance())
    }

    pub fn general_path(&self) -> PathBuf {
        self.root_dir.join("shared").join("general.json")
    }

    pub fn load_general(&self) -> GeneralSettings {
        self.load_or_default(&self.general_path())
    }

    pub fn save_general(&self, settings: &GeneralSettings) -> WinZResult<()> {
        self.write_atomic(&self.general_path(), settings)
    }

    pub fn load_hub(&self) -> HubSettings {
        self.load_or_default::<HubSettings>(&self.hub_path())
            .sanitized()
    }

    pub fn save_hub(&self, settings: &HubSettings) -> WinZResult<HubSettings> {
        let clean = settings.clone().sanitized();
        self.write_atomic(&self.hub_path(), &clean)?;
        Ok(clean)
    }

    pub fn init_defaults_if_missing(&self) -> WinZResult<()> {
        self.ensure_dirs()?;
        if !self.appearance_path().exists() {
            self.write_atomic(&self.appearance_path(), &AppearanceConfig::default())?;
        }
        Ok(())
    }

    fn load_or_default<T>(&self, path: &Path) -> T
    where
        T: DeserializeOwned + Default,
    {
        fs::read_to_string(path)
            .map(|raw| parse_or_default(path, &raw))
            .unwrap_or_default()
    }

    fn write_atomic<T>(&self, path: &Path, value: &T) -> WinZResult<()>
    where
        T: Serialize,
    {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let serialized = serde_json::to_string_pretty(value)?;
        let tmp_path = path.with_extension("json.tmp");
        {
            use std::io::Write;
            let mut file = fs::File::create(&tmp_path)?;
            file.write_all(serialized.as_bytes())?;
            file.sync_all()?;
        }
        if let Err(err) = fs::rename(&tmp_path, path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err.into());
        }
        Ok(())
    }
}

fn parse_or_default<T>(path: &Path, raw: &str) -> T
where
    T: DeserializeOwned + Default,
{
    serde_json::from_str(raw).unwrap_or_else(|_| {
        let _ = fs::write(path.with_extension("json.bad"), raw);
        T::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::theme::theme_preset;
    use serde_json::json;
    use tempfile::TempDir;

    fn store(dir: &TempDir) -> ConfigStore {
        let store = ConfigStore::with_root(dir.path().join("WinZ"));
        store.init_defaults_if_missing().expect("init defaults");
        store
    }

    fn z_bar() -> AppManifest {
        AppManifest::parse(include_str!("../../apps/z-bar.json")).expect("manifest")
    }

    #[test]
    fn resolves_expected_relative_paths() {
        let store = ConfigStore::with_root(PathBuf::from(r"C:\Users\Test\WinZ"));
        assert!(store
            .appearance_path()
            .ends_with(Path::new("WinZ/shared/appearance.json")));
        assert!(store
            .app_settings_path("z-bar")
            .ends_with(Path::new("WinZ/z-bar/settings.json")));
        assert!(store
            .hub_path()
            .ends_with(Path::new("WinZ/z-hub/config.json")));
    }

    #[test]
    fn enforces_safe_limits() {
        let dir = TempDir::new().expect("temp dir");
        let saved = store(&dir)
            .save_appearance(&AppearanceConfig {
                glass_opacity: 5.0,
                icon_size: 5000,
                island_radius: 999,
                tint_color: "bad".to_string(),
                ..AppearanceConfig::default()
            })
            .expect("save appearance");
        assert!((saved.glass_opacity - 0.72).abs() < f32::EPSILON);
        assert_eq!(saved.icon_size, 26);
        assert_eq!(saved.island_radius, 18);
        assert_eq!(saved.tint_color, "#071b18");
    }

    #[test]
    fn reads_the_glass_of_the_previous_schema() {
        for (old, expected) in [("blur", GlassStyle::Soft), ("acrylic", GlassStyle::Flat)] {
            let raw = json!({"backdropStyle": old, "themePreset": "crimson"}).to_string();
            let look: AppearanceConfig = serde_json::from_str(&raw).expect("old file");
            assert_eq!(look.glass_style, expected);
            assert_eq!(look.theme_preset, "crimson");
        }
    }

    #[test]
    fn an_app_follows_the_shared_look_until_it_has_its_own() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        let aurora = store
            .load_appearance()
            .with_preset(theme_preset("aurora").expect("aurora"));
        store.save_appearance(&aurora).expect("shared");
        assert_eq!(store.look_of("z-bar"), aurora);

        let own = aurora
            .clone()
            .with_preset(theme_preset("crimson").expect("crimson"));
        store
            .save_app_appearance("z-bar", Some(&own))
            .expect("own look");
        assert_eq!(store.look_of("z-bar"), own);
        assert_eq!(store.look_of("z-file"), aurora);

        store
            .save_app_appearance("z-bar", None)
            .expect("sync again");
        assert_eq!(store.look_of("z-bar"), aurora);
    }

    #[test]
    fn saving_one_value_keeps_the_look_and_values_of_a_newer_app() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        let path = store.app_settings_path("z-bar");
        fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        fs::write(
            &path,
            json!({"ownAppearance": {"themePreset": "amber"}, "values": {"fromTheFuture": 7}})
                .to_string(),
        )
        .expect("write");

        let saved = store
            .save_app_value(&z_bar(), "edge", &json!("left"))
            .expect("saved");
        assert_eq!(saved.values["edge"], json!("left"));
        assert_eq!(saved.values["fromTheFuture"], json!(7));
        assert_eq!(store.load_app("z-bar"), saved);
        assert_eq!(store.look_of("z-bar").theme_preset, "amber");

        assert!(store
            .save_app_value(&z_bar(), "edge", &json!("nowhere"))
            .is_err());
        assert_eq!(store.load_app("z-bar"), saved);
    }

    #[test]
    fn the_language_is_shared_and_vietnamese_until_chosen() {
        use crate::core::locale::Language;
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        assert_eq!(store.load_general().language, Language::Vi);
        let english = GeneralSettings {
            language: Language::En,
        };
        store.save_general(&english).expect("saved");
        assert_eq!(store.load_general(), english);
        let raw = fs::read_to_string(store.general_path()).expect("file");
        assert!(raw.contains("\"language\": \"en\""), "{raw}");
    }

    #[test]
    fn falls_back_safely_on_corrupted_json() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        let path = store.app_settings_path("z-bar");
        fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        fs::write(&path, "{ invalid json").expect("write invalid");

        assert_eq!(store.load_app("z-bar"), AppSettings::default());
        let backup =
            fs::read_to_string(path.with_extension("json.bad")).expect("corrupted file is kept");
        assert_eq!(backup, "{ invalid json");
    }

    #[test]
    fn atomic_write_replaces_existing_file_without_leftovers() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        for size in ["roomy", "compact"] {
            store
                .save_app_value(&z_bar(), "size", &json!(size))
                .expect("save");
        }
        let path = store.app_settings_path("z-bar");
        assert_eq!(store.load_app("z-bar").values["size"], json!("compact"));
        assert!(!path.with_extension("json.tmp").exists());
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_treated_as_empty() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        fs::create_dir_all(store.app_settings_path("z-bar")).expect("unreadable path");
        assert!(store.load_app_for_update("z-bar").is_err());
        assert_eq!(
            store.load_app_for_update("z-file").expect("missing file"),
            AppSettings::default()
        );
    }
}
