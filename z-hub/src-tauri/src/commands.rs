use crate::core::log::HubLogEntry;
use crate::core::module::{HubModuleInfo, ModuleId, RelocateChoice};
use crate::core::release::UpdateInfo;
use crate::services::hub::{AppPage, HubInfo, HubService, RestoreReport};
use crate::services::update::UreqClient;
use serde_json::Value;
use std::sync::Arc;
use tauri::State;
use winz_shared::{t, tf, AppearanceConfig, GeneralSettings, HubSettings, WinZError, WinZResult};

pub type Hub = Arc<HubService<UreqClient>>;

async fn blocking<T: Send + 'static>(
    hub: &State<'_, Hub>,
    work: impl FnOnce(&HubService<UreqClient>) -> T + Send + 'static,
) -> WinZResult<T> {
    let hub = Arc::clone(hub);
    tauri::async_runtime::spawn_blocking(move || work(&hub))
        .await
        .map_err(|err| WinZError::Platform(tf("việc chạy nền bị lỗi: {}", &[&err])))
}

#[tauri::command]
pub async fn get_hub_info(hub: State<'_, Hub>) -> WinZResult<HubInfo> {
    blocking(&hub, HubService::info).await
}

#[tauri::command]
pub async fn get_log(hub: State<'_, Hub>) -> WinZResult<Vec<HubLogEntry>> {
    blocking(&hub, HubService::log_entries).await
}

#[tauri::command]
pub async fn list_modules(hub: State<'_, Hub>) -> WinZResult<Vec<HubModuleInfo>> {
    blocking(&hub, HubService::modules).await
}

#[tauri::command]
pub async fn start_module(hub: State<'_, Hub>, id: ModuleId) -> WinZResult<()> {
    blocking(&hub, move |hub| hub.start(id)).await?
}

#[tauri::command]
pub async fn stop_module(hub: State<'_, Hub>, id: ModuleId, force: bool) -> WinZResult<()> {
    blocking(&hub, move |hub| hub.stop(id, force)).await?
}

#[tauri::command]
pub async fn restart_module(hub: State<'_, Hub>, id: ModuleId) -> WinZResult<()> {
    blocking(&hub, move |hub| hub.restart(id)).await?
}

#[tauri::command]
pub async fn emergency_restore(hub: State<'_, Hub>) -> WinZResult<RestoreReport> {
    blocking(&hub, |hub| hub.emergency_restore(t("nút trong Z Hub"))).await
}

#[tauri::command]
pub async fn get_settings(hub: State<'_, Hub>) -> WinZResult<HubSettings> {
    blocking(&hub, HubService::settings).await
}

#[tauri::command]
pub async fn save_settings(hub: State<'_, Hub>, settings: HubSettings) -> WinZResult<HubSettings> {
    blocking(&hub, move |hub| hub.save_settings(&settings)).await?
}

#[tauri::command]
pub async fn get_appearance(hub: State<'_, Hub>) -> WinZResult<AppearanceConfig> {
    blocking(&hub, HubService::appearance).await
}

#[tauri::command]
pub async fn save_appearance(
    hub: State<'_, Hub>,
    config: AppearanceConfig,
) -> WinZResult<AppearanceConfig> {
    blocking(&hub, move |hub| hub.save_appearance(&config)).await?
}

#[tauri::command]
pub async fn get_general(hub: State<'_, Hub>) -> WinZResult<GeneralSettings> {
    blocking(&hub, HubService::general).await
}

#[tauri::command]
pub async fn save_general(
    hub: State<'_, Hub>,
    settings: GeneralSettings,
) -> WinZResult<GeneralSettings> {
    blocking(&hub, move |hub| hub.save_general(&settings)).await?
}

#[tauri::command]
pub async fn check_update(hub: State<'_, Hub>, id: ModuleId) -> WinZResult<UpdateInfo> {
    blocking(&hub, move |hub| hub.check_update(id)).await?
}

#[tauri::command]
pub async fn install_update(hub: State<'_, Hub>, id: ModuleId, version: String) -> WinZResult<()> {
    blocking(&hub, move |hub| hub.install_update(id, &version)).await?
}

#[tauri::command]
pub async fn rollback_module(hub: State<'_, Hub>, id: ModuleId) -> WinZResult<()> {
    blocking(&hub, move |hub| hub.roll_back(id)).await?
}

#[tauri::command]
pub async fn list_app_pages(hub: State<'_, Hub>) -> WinZResult<Vec<AppPage>> {
    blocking(&hub, HubService::app_pages).await
}

#[tauri::command]
pub async fn save_app_value(
    hub: State<'_, Hub>,
    id: ModuleId,
    key: String,
    value: Value,
) -> WinZResult<AppPage> {
    blocking(&hub, move |hub| hub.save_app_value(id, &key, &value)).await?
}

#[tauri::command]
pub async fn save_app_appearance(
    hub: State<'_, Hub>,
    id: ModuleId,
    own: Option<AppearanceConfig>,
) -> WinZResult<AppPage> {
    blocking(&hub, move |hub| hub.save_app_appearance(id, own.as_ref())).await?
}

#[tauri::command]
pub async fn relocate_module(
    hub: State<'_, Hub>,
    id: ModuleId,
    choice: RelocateChoice,
) -> WinZResult<()> {
    blocking(&hub, move |hub| hub.relocate(id, choice)).await?
}
