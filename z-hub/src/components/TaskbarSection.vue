<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import type { HubModuleInfo } from '@winz/ui';
import { useHub } from '../composables/useHub';
import { hub } from '../lib/ipc';
import IconGlyph from './IconGlyph.vue';
import SettingRow from './SettingRow.vue';
import ToggleSwitch from './ToggleSwitch.vue';
import { t, tf } from '../lib/locale';

const props = defineProps<{ module: HubModuleInfo }>();
const { info, settings, saveSettings, refreshModules, restoreTaskbar, fail } = useHub();

const asking = ref(false);
const busy = ref(false);
const hotkey = ref('');

watch(
  () => settings.value?.emergencyHotkey,
  (saved) => {
    hotkey.value = saved ?? '';
  },
  { immediate: true },
);

const shellMode = computed(() => settings.value?.shellModeEnabled === true);
const needsRestart = computed(
  () =>
    props.module.status === 'running' && (props.module.runtimeMode === 'shell') !== shellMode.value,
);
const keyStatus = computed(() => {
  const status = info.value?.hotkey;
  if (!status) {
    return '';
  }
  if (status.registered) {
    return tf('{} đang hoạt động', status.accelerator);
  }
  return status.heldByZBar ? t('Z Bar đang giữ phím này') : tf('Chưa hoạt động: {}', status.error);
});

async function run(work: () => Promise<unknown>): Promise<void> {
  busy.value = true;
  try {
    await work();
  } catch (error) {
    fail(error);
  } finally {
    busy.value = false;
    await refreshModules().catch(fail);
  }
}

function toggle(on: boolean): void {
  asking.value = on;
  if (!on) {
    void run(() => saveSettings({ shellModeEnabled: false }));
  }
}

function confirm(): void {
  asking.value = false;
  void run(() => saveSettings({ shellModeEnabled: true }));
}

async function saveHotkey(): Promise<void> {
  const typed = hotkey.value.trim();
  if (typed !== settings.value?.emergencyHotkey && !(await saveSettings({ emergencyHotkey: typed }))) {
    hotkey.value = settings.value?.emergencyHotkey ?? '';
  }
}
</script>

<template>
  <section class="card">
    <SettingRow
      :label="t('Thay Taskbar của Windows')"
      :hint="
        shellMode
          ? t('Z Bar sẽ ẩn Taskbar khi mở')
          : t('Đang tắt: Z Bar chạy cạnh Taskbar, Taskbar giữ nguyên')
      "
    >
      <IconGlyph class="shield" name="shield" :size="26" :weight="1.7" />
      <button
        v-if="needsRestart"
        type="button"
        class="button"
        :disabled="busy"
        @click="run(() => hub.restart('z-bar'))"
      >
        {{ t('Mở lại Z Bar để áp dụng') }}
      </button>
      <ToggleSwitch
        :on="shellMode || asking"
        :label="t('Thay Taskbar của Windows')"
        :disabled="busy || !settings"
        @change="toggle"
      />
    </SettingRow>
    <div v-if="asking" class="ask" role="alert">
      <p>
        {{ tf('Z Bar sẽ ẩn Taskbar. Nếu có gì không ổn, bấm {} để lấy lại ngay. Bật chứ?', settings?.emergencyHotkey) }}
      </p>
      <button type="button" class="button" @click="asking = false">{{ t('Để sau') }}</button>
      <button type="button" class="button primary" @click="confirm">{{ t('Bật') }}</button>
    </div>
    <SettingRow :label="t('Phím khẩn cấp')" :hint="keyStatus">
      <input
        v-model="hotkey"
        class="field"
        type="text"
        :aria-label="t('Phím khẩn cấp')"
        spellcheck="false"
        autocomplete="off"
        @change="saveHotkey"
      />
      <button type="button" class="button" :disabled="busy" @click="run(restoreTaskbar)">
        {{ t('Trả lại Taskbar') }}
      </button>
    </SettingRow>
  </section>
</template>

<style scoped>
.card {
  padding: 4px 18px;
}

.card > :deep(.setting:last-child) {
  border-bottom: 0;
}

.shield {
  order: -1;
  color: var(--winz-accent);
}

.ask {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px;
  padding: 12px 0;
  border-bottom: 1px solid var(--winz-line);
}

.ask p {
  flex: 1 1 320px;
}

.field {
  width: 190px;
}
</style>
