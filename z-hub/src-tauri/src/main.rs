#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
#[cfg(test)]
mod contract_tests;
mod core;
mod platform;
mod services;

use crate::commands::Hub;
use crate::core::hotkey::Hotkey;
use crate::core::log::{HubLogEntry, HubLogLevel};
use crate::core::module::{ModuleId, RelocateProgress};
use crate::core::release::UpdateProgress;
use crate::platform::hotkey::HotkeyListener;
use crate::services::hub::{HotkeyRegistrar, HubEvents, HubPlaces, HubService, RestoreReport};
use crate::services::update::UreqClient;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use winz_shared::{
    AppearanceConfig, ConfigChangeScope, ConfigStore, ConfigWatcher, ThemeMode, WinZError,
    WinZResult,
};

const EVENT_LOG: &str = "hub-log";
const EVENT_RESTORED: &str = "hub-restored";
const EVENT_UPDATE_PROGRESS: &str = "hub-update-progress";
const EVENT_APPEARANCE: &str = "hub-appearance-changed";
const EVENT_GENERAL: &str = "hub-general-changed";
const EVENT_APP: &str = "hub-app-changed";
const EVENT_RELOCATE_PROGRESS: &str = "hub-relocate-progress";

struct AppEvents(AppHandle);

impl HubEvents for AppEvents {
    fn log(&self, entry: &HubLogEntry) {
        let _ = self.0.emit(EVENT_LOG, entry);
    }

    fn update_progress(&self, progress: &UpdateProgress) {
        let _ = self.0.emit(EVENT_UPDATE_PROGRESS, progress);
    }

    fn relocate_progress(&self, progress: &RelocateProgress) {
        let _ = self.0.emit(EVENT_RELOCATE_PROGRESS, progress);
    }

    fn restored(&self, report: &RestoreReport) {
        let _ = self.0.emit(EVENT_RESTORED, report);
    }
}

impl HotkeyRegistrar for HotkeyListener {
    fn register(&self, hotkey: Hotkey) -> WinZResult<()> {
        HotkeyListener::register(self, hotkey)
    }

    fn release(&self) -> WinZResult<()> {
        HotkeyListener::release(self)
    }
}

struct WatcherGuard(#[allow(dead_code)] ConfigWatcher);

fn set_up(app: &AppHandle) -> WinZResult<()> {
    let store = ConfigStore::for_current_user()?;
    store.ensure_dirs()?;
    let places = HubPlaces {
        hub_dir: std::env::current_exe()?
            .parent()
            .ok_or(WinZError::ConfigDirUnavailable)?
            .to_path_buf(),
        old_modules_dir: dirs::data_local_dir()
            .ok_or(WinZError::ConfigDirUnavailable)?
            .join("WinZ")
            .join("modules"),
    };
    let watched_dir = store.root_dir().to_path_buf();
    let hub: Hub = Arc::new(HubService::new(
        store,
        places,
        UreqClient,
        Box::new(AppEvents(app.clone())),
    ));

    hub.general();
    hub.prepare_apps_dir();

    let on_hotkey = Arc::clone(&hub);
    let listener = HotkeyListener::start(move || {
        let hub = Arc::clone(&on_hotkey);
        std::thread::spawn(move || hub.emergency_restore("phím tắt"));
    });
    hub.attach_hotkey(listener.map(|listener| Box::new(listener) as Box<dyn HotkeyRegistrar>));

    apply_window_theme(app, &hub.appearance());
    let watched_hub = Arc::clone(&hub);
    let watched_app = app.clone();
    let watcher = ConfigWatcher::start(&watched_dir, move |scope| match scope {
        ConfigChangeScope::Appearance => {
            let appearance = watched_hub.appearance();
            apply_window_theme(&watched_app, &appearance);
            let _ = watched_app.emit(EVENT_APPEARANCE, &appearance);
        }
        ConfigChangeScope::App(slug) => {
            if let Some(Ok(page)) = ModuleId::from_slug(&slug).map(|id| watched_hub.app_page(id)) {
                let _ = watched_app.emit(EVENT_APP, &page);
            }
        }
        ConfigChangeScope::General => {
            let _ = watched_app.emit(EVENT_GENERAL, &watched_hub.general());
        }
        ConfigChangeScope::Other => {}
    });
    match watcher {
        Ok(watcher) => {
            app.manage(WatcherGuard(watcher));
        }
        Err(err) => hub.log(
            HubLogLevel::Warn,
            format!("Thay đổi từ app khác sẽ không hiện ngay trong Hub: {err}"),
        ),
    }
    app.manage(hub);
    Ok(())
}

fn apply_window_theme(app: &AppHandle, appearance: &AppearanceConfig) {
    let theme = match appearance.theme {
        ThemeMode::Dark => tauri::Theme::Dark,
        ThemeMode::Light => tauri::Theme::Light,
    };
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_theme(Some(theme));
    }
}

fn main() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .setup(|app| Ok(set_up(app.handle())?))
        .invoke_handler(tauri::generate_handler![
            commands::get_hub_info,
            commands::get_log,
            commands::list_modules,
            commands::start_module,
            commands::stop_module,
            commands::restart_module,
            commands::emergency_restore,
            commands::get_settings,
            commands::save_settings,
            commands::get_appearance,
            commands::save_appearance,
            commands::get_general,
            commands::save_general,
            commands::check_update,
            commands::install_update,
            commands::rollback_module,
            commands::list_app_pages,
            commands::save_app_value,
            commands::save_app_appearance,
            commands::relocate_module,
        ])
        .run(tauri::generate_context!());
    if let Err(err) = result {
        eprintln!("z-hub could not start: {err}");
        std::process::exit(1);
    }
}
