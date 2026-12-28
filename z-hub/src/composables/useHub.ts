import { computed, reactive, readonly, ref } from 'vue';
import { applyAppearanceTokens, HUB_LOG_CAPACITY } from '@winz/ui';
import type {
  AppearanceConfig,
  AppPage,
  HubInfo,
  HubLogEntry,
  HubModuleId,
  HubModuleInfo,
  HubSettings,
  Language,
  RelocateChoice,
  RelocateStep,
  RestoreReport,
  SettingValue,
  UpdateInfo,
  UpdateProgress,
} from '@winz/ui';
import { errorMessage, hub, onHubEvent } from '../lib/ipc';
import { language, t, tf } from '../lib/locale';

const REFRESH_INTERVAL_MS = 3000;
const SAVE_DELAY_MS = 120;

export interface Notice {
  tone: 'success' | 'danger';
  text: string;
}

const info = ref<HubInfo | null>(null);
const modules = ref<HubModuleInfo[]>([]);
const pages = ref<AppPage[]>([]);
const settings = ref<HubSettings | null>(null);
const appearance = ref<AppearanceConfig | null>(null);
const log = ref<HubLogEntry[]>([]);
const notice = ref<Notice | null>(null);
const updates = reactive<Partial<Record<HubModuleId, UpdateInfo>>>({});
const downloads = reactive<Partial<Record<HubModuleId, UpdateProgress>>>({});
const moving = reactive<Partial<Record<HubModuleId, RelocateStep>>>({});

const followers = computed(() =>
  pages.value.filter(
    (page) =>
      page.ownAppearance === null &&
      modules.value.some((module) => module.id === page.id && module.status !== 'not-installed'),
  ),
);

function fail(error: unknown): void {
  notice.value = { tone: 'danger', text: errorMessage(error) };
}

let saveTimer: number | undefined;
let savesRunning = 0;

function adoptAppearance(config: AppearanceConfig): void {
  appearance.value = config;
  applyAppearanceTokens(config);
}

async function flushAppearance(): Promise<void> {
  saveTimer = undefined;
  if (!appearance.value) {
    return;
  }
  savesRunning += 1;
  try {
    await hub.saveAppearance(appearance.value);
  } catch (error) {
    fail(error);
  } finally {
    savesRunning -= 1;
  }
}

function editAppearance(next: AppearanceConfig): void {
  adoptAppearance(next);
  window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => void flushAppearance(), SAVE_DELAY_MS);
}

const appWrites: Partial<Record<HubModuleId, number>> = {};

function adoptPage(page: AppPage): void {
  if (!appWrites[page.id]) {
    pages.value = pages.value.map((current) => (current.id === page.id ? page : current));
  }
}

async function writePage(
  id: HubModuleId,
  patch: Partial<AppPage>,
  write: () => Promise<AppPage>,
): Promise<void> {
  pages.value = pages.value.map((page) => (page.id === id ? { ...page, ...patch } : page));
  appWrites[id] = (appWrites[id] ?? 0) + 1;
  let saved: AppPage | null = null;
  try {
    saved = await write();
  } catch (error) {
    fail(error);
  } finally {
    appWrites[id] = (appWrites[id] ?? 1) - 1;
  }
  if (saved) {
    adoptPage(saved);
  } else {
    await refreshPages().catch(fail);
  }
}

function setAppValue(page: AppPage, key: string, value: SettingValue): Promise<void> {
  return writePage(page.id, { values: { ...page.values, [key]: value } }, () =>
    hub.saveAppValue(page.id, key, value),
  );
}

function setOwnAppearance(page: AppPage, own: AppearanceConfig | null): Promise<void> {
  return writePage(page.id, { ownAppearance: own }, () => hub.saveAppAppearance(page.id, own));
}

async function refreshPages(): Promise<void> {
  const list = await hub.appPages();
  pages.value = list.map(
    (page) => (appWrites[page.id] && pages.value.find((old) => old.id === page.id)) || page,
  );
}

function installKey(list: HubModuleInfo[]): string {
  return list.map((module) => `${module.installDir}|${module.version}|${module.status}`).join('\n');
}

let refreshing: Promise<void> | null = null;

function refreshModules(): Promise<void> {
  refreshing ??= (async () => {
    const list = await hub.modules();
    const changed = installKey(list) !== installKey(modules.value);
    modules.value = list;
    info.value = await hub.info();
    if (changed) {
      await refreshPages();
    }
  })().finally(() => {
    refreshing = null;
  });
  return refreshing;
}

async function saveSettings(patch: Partial<HubSettings>): Promise<boolean> {
  if (!settings.value) {
    return false;
  }
  try {
    settings.value = await hub.saveSettings({ ...settings.value, ...patch });
    return true;
  } catch (error) {
    fail(error);
    return false;
  } finally {
    await refreshModules().catch(fail);
  }
}

async function setLanguage(next: Language): Promise<void> {
  const before = language.value;
  language.value = next;
  try {
    language.value = (await hub.saveGeneral({ language: next })).language;
  } catch (error) {
    language.value = before;
    fail(error);
  }
}

async function relocate(module: HubModuleInfo, choice: RelocateChoice): Promise<void> {
  moving[module.id] = 'stop';
  try {
    await hub.relocate(module.id, choice);
    notice.value = { tone: 'success', text: tf('{} đã nằm trong thư mục của Z Hub.', module.name) };
  } catch (error) {
    fail(error);
  } finally {
    delete moving[module.id];
    await refreshModules().catch(fail);
  }
}

async function checkUpdates(): Promise<void> {
  for (const module of modules.value) {
    updates[module.id] = await hub.checkUpdate(module.id);
  }
}

function describeRestore(report: RestoreReport): Notice {
  if (!report.taskbarVisible) {
    return {
      tone: 'danger',
      text: t('Taskbar vẫn bị ẩn. Mở Task Manager (Ctrl+Shift+Esc) rồi khởi động lại Windows Explorer nhé.'),
    };
  }
  return {
    tone: 'success',
    text: report.stoppedProcesses
      ? t('Đã dừng Z Bar, Taskbar của Windows đang hiện.')
      : t('Taskbar của Windows đang hiện.'),
  };
}

async function restoreTaskbar(): Promise<void> {
  try {
    await hub.emergencyRestore();
  } catch (error) {
    fail(error);
  }
}

function appendLog(entries: HubLogEntry[]): void {
  const known = new Set(log.value.map((entry) => entry.seq));
  log.value = [...log.value, ...entries.filter((entry) => !known.has(entry.seq))]
    .sort((left, right) => left.seq - right.seq)
    .slice(-HUB_LOG_CAPACITY);
}

async function connect(): Promise<() => void> {
  const stops = await Promise.all([
    onHubEvent('hub-log', (entry) => appendLog([entry])),
    onHubEvent('hub-appearance-changed', (config) => {
      if (saveTimer === undefined && savesRunning === 0) {
        adoptAppearance(config);
      }
    }),
    onHubEvent('hub-app-changed', adoptPage),
    onHubEvent('hub-general-changed', (general) => {
      language.value = general.language;
    }),
    onHubEvent('hub-update-progress', (update) => {
      downloads[update.id] = update;
    }),
    onHubEvent('hub-relocate-progress', ({ id, step }) => {
      moving[id] = step;
    }),
    onHubEvent('hub-restored', (report) => {
      notice.value = describeRestore(report);
      void refreshModules().catch(fail);
    }),
  ]);
  const timer = window.setInterval(() => {
    if (!document.hidden) {
      void refreshModules().catch(() => undefined);
    }
  }, REFRESH_INTERVAL_MS);

  try {
    const [config, saved, entries, general] = await Promise.all([
      hub.appearance(),
      hub.settings(),
      hub.log(),
      hub.general(),
      refreshModules(),
    ]);
    language.value = general.language;
    adoptAppearance(config);
    settings.value = saved;
    appendLog(entries);
    if (saved.updatesEnabled && saved.releasesRepo) {
      void checkUpdates().catch(fail);
    }
  } catch (error) {
    fail(error);
  }

  return () => {
    window.clearInterval(timer);
    stops.forEach((stop) => stop());
  };
}

export function useHub() {
  return {
    info: readonly(info),
    modules,
    pages,
    settings,
    appearance,
    followers,
    log,
    notice,
    updates,
    downloads,
    moving,
    connect,
    fail,
    refreshModules,
    editAppearance,
    setAppValue,
    setOwnAppearance,
    setLanguage,
    saveSettings,
    relocate,
    checkUpdates,
    restoreTaskbar,
  };
}
