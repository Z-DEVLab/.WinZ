use crate::core::hotkey::HotkeyStatus;
use crate::core::log::{HubLogLevel, LogBuffer, LOG_CAPACITY};
use crate::core::module::{
    HubModuleInfo, HubModuleStatus, ModuleId, OldCopy, RelocateProgress, RelocateStep, RuntimeMode,
};
use crate::core::release::{UpdateInfo, UpdateProgress};
use crate::services::hub::{AppPage, HubInfo, RestoreReport};
use serde::Serialize;
use std::collections::BTreeSet;
use winz_shared::{
    AppManifest, AppearanceConfig, GeneralSettings, GlassStyle, HubSettings, Language,
    SettingValues, THEME_PRESETS,
};

const LOCALE_TS: &str = include_str!("../../src/lib/locale.ts");
const HUB_TS: &str = include_str!("../../../shared-ui/src/types/hub.ts");
const CONFIG_TS: &str = include_str!("../../../shared-ui/src/types/config.ts");

fn typescript_fields(source: &str, interface: &str) -> BTreeSet<String> {
    let start = format!("export interface {interface} {{");
    let body = source
        .split_once(&start)
        .and_then(|(_, rest)| rest.split_once('}'))
        .map(|(body, _)| body)
        .unwrap_or_else(|| panic!("{interface} is missing in shared-ui"));
    body.lines()
        .filter_map(|line| line.trim().split_once(':'))
        .map(|(name, _)| name.trim_end_matches('?').to_string())
        .collect()
}

fn rust_fields(value: &impl Serialize) -> BTreeSet<String> {
    let json = serde_json::to_value(value).expect("serializable");
    json.as_object().expect("struct").keys().cloned().collect()
}

fn assert_mirrored(source: &str, interface: &str, value: &impl Serialize) {
    assert_eq!(
        rust_fields(value),
        typescript_fields(source, interface),
        "{interface} differs between Rust and TypeScript"
    );
}

#[test]
fn typescript_interfaces_match_rust_structs() {
    let id = ModuleId::ZBar;
    assert_mirrored(CONFIG_TS, "AppearanceConfig", &AppearanceConfig::default());
    assert_mirrored(HUB_TS, "HubSettings", &HubSettings::default());
    assert_mirrored(HUB_TS, "GeneralSettings", &GeneralSettings::default());
    assert_mirrored(HUB_TS, "HotkeyStatus", &HotkeyStatus::default());
    assert_mirrored(
        HUB_TS,
        "HubInfo",
        &HubInfo {
            version: String::new(),
            config_dir: String::new(),
            hub_dir: String::new(),
            hotkey: HotkeyStatus::default(),
        },
    );
    assert_mirrored(
        HUB_TS,
        "HubModuleInfo",
        &HubModuleInfo {
            id,
            name: String::new(),
            install_dir: String::new(),
            status: HubModuleStatus::Stopped,
            version: None,
            runtime_mode: None,
            pids: Vec::new(),
            rollback_version: None,
            rollback_available: false,
            old_copy: None,
        },
    );
    assert_mirrored(
        HUB_TS,
        "OldCopy",
        &OldCopy {
            dir: String::new(),
            version: None,
            conflict: false,
        },
    );
    assert_mirrored(
        HUB_TS,
        "RelocateProgress",
        &RelocateProgress {
            id,
            step: RelocateStep::Stop,
        },
    );
    let manifest = AppManifest::parse(id.built_in_manifest()).expect("built-in manifest");
    assert_mirrored(HUB_TS, "AppManifest", &manifest);
    assert_mirrored(
        HUB_TS,
        "AppPage",
        &AppPage {
            id,
            manifest,
            values: SettingValues::new(),
            own_appearance: None,
            reads_settings: false,
        },
    );
    assert_mirrored(
        HUB_TS,
        "RestoreReport",
        &RestoreReport {
            stopped_processes: 0,
            module_restore_ran: false,
            module_restore_error: None,
            taskbars_shown: 0,
            taskbar_visible: true,
        },
    );
    assert_mirrored(
        HUB_TS,
        "UpdateInfo",
        &UpdateInfo {
            id,
            current_version: None,
            latest_version: None,
            update_available: false,
            asset_name: None,
            asset_size_bytes: 0,
            checksum_published: false,
            published_at: None,
        },
    );
    assert_mirrored(
        HUB_TS,
        "UpdateProgress",
        &UpdateProgress {
            id,
            received_bytes: 0,
            total_bytes: 0,
        },
    );
    let entry = LogBuffer::default().push(HubLogLevel::Info, String::new());
    assert_mirrored(HUB_TS, "HubLogEntry", &entry);
}

#[test]
fn typescript_unions_and_limits_match_rust() {
    let text = |value: serde_json::Result<String>| value.expect("text").replace('"', "'");
    for id in ModuleId::ALL {
        assert!(HUB_TS.contains(&text(serde_json::to_string(&id))));
    }
    for status in [
        HubModuleStatus::NotInstalled,
        HubModuleStatus::Stopped,
        HubModuleStatus::Running,
    ] {
        assert!(HUB_TS.contains(&text(serde_json::to_string(&status))));
    }
    for step in [
        RelocateStep::Stop,
        RelocateStep::Copy,
        RelocateStep::Verify,
        RelocateStep::Remove,
    ] {
        assert!(HUB_TS.contains(&text(serde_json::to_string(&step))));
    }
    for language in Language::ALL {
        assert!(HUB_TS.contains(&text(serde_json::to_string(&language))));
        assert!(LOCALE_TS.contains(language.name()));
    }
    for style in [GlassStyle::Soft, GlassStyle::Flat] {
        assert!(CONFIG_TS.contains(&text(serde_json::to_string(&style))));
    }
    for level in [HubLogLevel::Info, HubLogLevel::Warn, HubLogLevel::Error] {
        assert!(HUB_TS.contains(&text(serde_json::to_string(&level))));
    }
    for mode in [RuntimeMode::Try, RuntimeMode::Shell] {
        assert!(CONFIG_TS.contains(&text(serde_json::to_string(&mode))));
    }
    assert!(HUB_TS.contains(&format!("HUB_LOG_CAPACITY = {LOG_CAPACITY};")));
}

#[test]
fn typescript_theme_presets_match_rust() {
    let table = CONFIG_TS
        .split_once("WINZ_THEME_PRESETS")
        .map(|(_, table)| table)
        .expect("preset table");
    let mut rest = table;
    for preset in THEME_PRESETS {
        let row = [
            ("id", preset.id),
            ("name", preset.name),
            ("tintColor", preset.tint_color),
            ("accentColor", preset.accent_color),
            ("gradientColor", preset.gradient_color),
            ("onAccentColor", preset.on_accent_color),
        ];
        for (field, value) in row {
            let entry = format!("{field}: '{value}'");
            let (_, after) = rest
                .split_once(&entry)
                .unwrap_or_else(|| panic!("{entry} is missing or out of order"));
            rest = after;
        }
    }
    assert!(!rest.contains("id: '"), "TypeScript has extra presets");
}

#[test]
fn every_built_in_manifest_names_its_module() {
    for id in ModuleId::ALL {
        let manifest = AppManifest::parse(id.built_in_manifest()).expect("valid");
        assert_eq!(
            (manifest.id.as_str(), manifest.name.as_str()),
            (id.slug(), id.label())
        );
    }
}
