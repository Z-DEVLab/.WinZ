<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue';
import type { HubModuleId, HubModuleInfo } from '@winz/ui';
import { useHub } from '../composables/useHub';
import { hub } from '../lib/ipc';
import SettingRow from './SettingRow.vue';
import ToggleSwitch from './ToggleSwitch.vue';
import { t, tf } from '../lib/locale';

const {
  modules,
  settings,
  updates,
  downloads,
  saveSettings,
  checkUpdates,
  refreshModules,
  fail,
} = useHub();

const busy = ref<'check' | HubModuleId | null>(null);
const askRollback = reactive<Partial<Record<HubModuleId, boolean>>>({});
const repo = ref('');

watch(
  () => settings.value?.releasesRepo,
  (saved) => {
    repo.value = saved ?? '';
  },
  { immediate: true },
);

const enabled = computed(() => settings.value?.updatesEnabled === true);
const rows = computed(() =>
  modules.value.filter((module) => module.rollbackAvailable || updates[module.id]),
);

async function run(what: 'check' | HubModuleId, work: () => Promise<unknown>): Promise<void> {
  busy.value = what;
  try {
    await work();
  } catch (error) {
    fail(error);
  } finally {
    busy.value = null;
    await refreshModules().catch(fail);
  }
}

async function saveRepo(): Promise<void> {
  const typed = repo.value.trim();
  if (typed !== settings.value?.releasesRepo && !(await saveSettings({ releasesRepo: typed }))) {
    repo.value = settings.value?.releasesRepo ?? '';
  }
}

function install(module: HubModuleInfo, version: string): void {
  void run(module.id, async () => {
    try {
      await hub.installUpdate(module.id, version);
      delete updates[module.id];
    } finally {
      delete downloads[module.id];
    }
  });
}

function rollBack(module: HubModuleInfo): void {
  delete askRollback[module.id];
  void run(module.id, async () => {
    await hub.rollBack(module.id);
    delete updates[module.id];
  });
}

function verdict(module: HubModuleInfo): string {
  const update = updates[module.id];
  if (busy.value === module.id) {
    const download = downloads[module.id];
    return download?.totalBytes
      ? tf('Đang tải {}%', Math.round((download.receivedBytes / download.totalBytes) * 100))
      : t('Đang làm…');
  }
  if (!update) {
    return module.version ? tf('Đang dùng bản {}', module.version) : '';
  }
  if (!update.latestVersion) {
    return t('Chưa có bản phát hành nào');
  }
  if (!update.updateAvailable) {
    return tf('Đang là bản mới nhất, {}', update.latestVersion);
  }
  return update.checksumPublished
    ? tf('Có bản {}, Hub sẽ kiểm tra SHA-256 trước khi cài', update.latestVersion)
    : tf('Có bản {}, nhưng bản này không kèm mã kiểm tra nên Hub không xác minh được', update.latestVersion);
}
</script>

<template>
  <section class="updates">
    <SettingRow
      :label="t('Tự kiểm tra bản mới')"
      :hint="
        enabled
          ? t('Mỗi lần mở, Hub hỏi api.github.com và github.com. GitHub sẽ thấy địa chỉ IP của anh.')
          : t('Đang tắt thì Hub không gửi gì ra mạng')
      "
    >
      <ToggleSwitch
        :on="enabled"
        :label="t('Tự kiểm tra bản mới')"
        :disabled="!settings"
        @change="saveSettings({ updatesEnabled: $event })"
      />
    </SettingRow>
    <SettingRow v-if="enabled" :label="t('Kho phát hành')" :hint="t('Dạng https://github.com/owner/repo')">
      <input
        v-model="repo"
        class="field"
        type="text"
        :aria-label="t('Kho phát hành')"
        spellcheck="false"
        autocomplete="off"
        @change="saveRepo"
      />
      <button
        type="button"
        class="button"
        :disabled="busy !== null || !settings?.releasesRepo"
        @click="run('check', checkUpdates)"
      >
        {{ busy === 'check' ? t('Đang hỏi…') : t('Kiểm tra ngay') }}
      </button>
    </SettingRow>
    <SettingRow v-for="module in rows" :key="module.id" :label="module.name" :hint="verdict(module)">
      <button
        v-if="updates[module.id]?.updateAvailable"
        type="button"
        class="button primary"
        :disabled="busy !== null || module.status === 'running'"
        :title="module.status === 'running' ? tf('Hãy dừng {} trước', module.name) : undefined"
        @click="install(module, updates[module.id]!.latestVersion!)"
      >
        {{ t('Cài bản mới') }}
      </button>
      <template v-if="module.rollbackAvailable">
        <button
          v-if="!askRollback[module.id]"
          type="button"
          class="button"
          :disabled="busy !== null || module.status === 'running'"
          :title="module.status === 'running' ? tf('Hãy dừng {} trước', module.name) : undefined"
          @click="askRollback[module.id] = true"
        >
          {{ tf('Quay lại {}', module.rollbackVersion ? tf('bản {}', module.rollbackVersion) : t('bản trước')) }}
        </button>
        <template v-else>
          <button type="button" class="button" @click="delete askRollback[module.id]">{{ t('Thôi') }}</button>
          <button type="button" class="button primary" @click="rollBack(module)">
            {{ t('Đổi về bản trước') }}
          </button>
        </template>
      </template>
    </SettingRow>
  </section>
</template>

<style scoped>
.updates {
  border-top: 1px solid var(--winz-line);
}

.field {
  width: 300px;
}
</style>
