import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AppearanceConfig,
  AppPage,
  GeneralSettings,
  HubInfo,
  HubLogEntry,
  HubModuleId,
  HubModuleInfo,
  HubSettings,
  RelocateChoice,
  RelocateProgress,
  RestoreReport,
  SettingValue,
  UpdateInfo,
  UpdateProgress,
  WinZErrorPayload,
} from '@winz/ui';

export const hub = {
  info: () => invoke<HubInfo>('get_hub_info'),
  log: () => invoke<HubLogEntry[]>('get_log'),
  modules: () => invoke<HubModuleInfo[]>('list_modules'),
  start: (id: HubModuleId) => invoke<null>('start_module', { id }),
  stop: (id: HubModuleId, force: boolean) => invoke<null>('stop_module', { id, force }),
  restart: (id: HubModuleId) => invoke<null>('restart_module', { id }),
  relocate: (id: HubModuleId, choice: RelocateChoice) =>
    invoke<null>('relocate_module', { id, choice }),
  emergencyRestore: () => invoke<RestoreReport>('emergency_restore'),
  settings: () => invoke<HubSettings>('get_settings'),
  saveSettings: (settings: HubSettings) => invoke<HubSettings>('save_settings', { settings }),
  appearance: () => invoke<AppearanceConfig>('get_appearance'),
  saveAppearance: (config: AppearanceConfig) =>
    invoke<AppearanceConfig>('save_appearance', { config }),
  general: () => invoke<GeneralSettings>('get_general'),
  saveGeneral: (settings: GeneralSettings) =>
    invoke<GeneralSettings>('save_general', { settings }),
  appPages: () => invoke<AppPage[]>('list_app_pages'),
  saveAppValue: (id: HubModuleId, key: string, value: SettingValue) =>
    invoke<AppPage>('save_app_value', { id, key, value }),
  saveAppAppearance: (id: HubModuleId, own: AppearanceConfig | null) =>
    invoke<AppPage>('save_app_appearance', { id, own }),
  checkUpdate: (id: HubModuleId) => invoke<UpdateInfo>('check_update', { id }),
  installUpdate: (id: HubModuleId, version: string) =>
    invoke<null>('install_update', { id, version }),
  rollBack: (id: HubModuleId) => invoke<null>('rollback_module', { id }),
};

interface HubEventMap {
  'hub-log': HubLogEntry;
  'hub-restored': RestoreReport;
  'hub-update-progress': UpdateProgress;
  'hub-relocate-progress': RelocateProgress;
  'hub-appearance-changed': AppearanceConfig;
  'hub-app-changed': AppPage;
  'hub-general-changed': GeneralSettings;
}

export function onHubEvent<K extends keyof HubEventMap>(
  name: K,
  handler: (payload: HubEventMap[K]) => void,
): Promise<UnlistenFn> {
  return listen<HubEventMap[K]>(name, (event) => handler(event.payload));
}

function isErrorPayload(value: unknown): value is WinZErrorPayload {
  return typeof value === 'object' && value !== null && 'code' in value && 'message' in value;
}

export function errorMessage(error: unknown): string {
  const text = isErrorPayload(error)
    ? error.message
    : error instanceof Error
      ? error.message
      : String(error);
  return text.charAt(0).toUpperCase() + text.slice(1);
}
