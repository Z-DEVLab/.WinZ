pub mod core;
pub mod services;

pub use crate::core::app::{
    AppManifest, AppSetting, AppSettings, SettingKind, SettingOption, SettingValues,
    APP_MANIFEST_FILE, TRAY_MARK,
};
pub use crate::core::config::{AppearanceConfig, ConfigStore, GlassStyle, ThemeMode};
pub use crate::core::error::{WinZError, WinZResult};
pub use crate::core::hotkey::Hotkey;
pub use crate::core::hub::HubSettings;
pub use crate::core::locale::{
    decimal, language, set_language, t, tf, translate, GeneralSettings, Language,
};
pub use crate::core::theme::{theme_preset, ThemePreset, THEME_PRESETS};
pub use crate::services::watcher::{ConfigChangeScope, ConfigWatcher};
