import type { AppearanceConfig, RuntimeMode } from './config';

export type HubModuleId = 'z-bar' | 'z-file';

export type HubModuleStatus = 'not-installed' | 'stopped' | 'running';

export type HubLogLevel = 'info' | 'warn' | 'error';

export interface HubModuleInfo {
  id: HubModuleId;
  name: string;
  installDir: string;
  status: HubModuleStatus;
  version: string | null;
  runtimeMode: RuntimeMode | null;
  pids: number[];
  rollbackVersion: string | null;
  rollbackAvailable: boolean;
  oldCopy: OldCopy | null;
}

export interface OldCopy {
  dir: string;
  version: string | null;
  conflict: boolean;
}

export type RelocateChoice = 'move' | 'use-old' | 'use-new';

export type RelocateStep = 'stop' | 'copy' | 'verify' | 'remove';

export interface RelocateProgress {
  id: HubModuleId;
  step: RelocateStep;
}

export interface SettingOption {
  value: string;
  label: string;
  icon?: string;
}

interface SettingBase {
  key: string;
  label: string;
  hint: string;
}

export interface SwitchSetting extends SettingBase {
  type: 'switch';
  default: boolean;
}

export interface ChoiceSetting extends SettingBase {
  type: 'choice';
  default: string;
  options: SettingOption[];
}

export interface MultiSetting extends SettingBase {
  type: 'multi';
  default: string[];
  min: number;
  options: SettingOption[];
}

export type AppSetting = SwitchSetting | ChoiceSetting | MultiSetting;

export type SettingValue = boolean | string | string[];

export interface AppManifest {
  id: HubModuleId;
  name: string;
  description: string;
  settings: AppSetting[];
}

export interface AppPage {
  id: HubModuleId;
  manifest: AppManifest;
  values: Record<string, SettingValue>;
  ownAppearance: AppearanceConfig | null;
  readsSettings: boolean;
}

export type Language = 'vi' | 'en';

export interface GeneralSettings {
  language: Language;
}

export interface HubSettings {
  shellModeEnabled: boolean;
  emergencyHotkey: string;
  updatesEnabled: boolean;
  releasesRepo: string;
}

export interface HotkeyStatus {
  accelerator: string;
  registered: boolean;
  heldByZBar: boolean;
  error: string | null;
}

export interface HubInfo {
  version: string;
  configDir: string;
  hubDir: string;
  hotkey: HotkeyStatus;
}

export interface RestoreReport {
  stoppedProcesses: number;
  moduleRestoreRan: boolean;
  moduleRestoreError: string | null;
  taskbarsShown: number;
  taskbarVisible: boolean;
}

export interface UpdateInfo {
  id: HubModuleId;
  currentVersion: string | null;
  latestVersion: string | null;
  updateAvailable: boolean;
  assetName: string | null;
  assetSizeBytes: number;
  checksumPublished: boolean;
  publishedAt: string | null;
}

export interface UpdateProgress {
  id: HubModuleId;
  receivedBytes: number;
  totalBytes: number;
}

export interface HubLogEntry {
  seq: number;
  timestampMs: number;
  level: HubLogLevel;
  message: string;
}

export const HUB_LOG_CAPACITY = 200;
