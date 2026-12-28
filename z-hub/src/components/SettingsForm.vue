<script setup lang="ts">
import { computed } from 'vue';
import type { AppPage, ChoiceSetting, MultiSetting, SwitchSetting } from '@winz/ui';
import { useHub } from '../composables/useHub';
import { t } from '../lib/locale';
import SegmentedChoice from './SegmentedChoice.vue';
import SettingRow from './SettingRow.vue';
import ToggleSwitch from './ToggleSwitch.vue';

const props = defineProps<{ page: AppPage }>();
const { setAppValue } = useHub();

const choices = computed(() =>
  props.page.manifest.settings.filter(
    (setting): setting is ChoiceSetting | MultiSetting => setting.type !== 'switch',
  ),
);
const switches = computed(() =>
  props.page.manifest.settings.filter(
    (setting): setting is SwitchSetting => setting.type === 'switch',
  ),
);

function selected(key: string): string[] {
  const value = props.page.values[key];
  if (Array.isArray(value)) {
    return value;
  }
  return typeof value === 'string' ? [value] : [];
}

function pick(setting: ChoiceSetting | MultiSetting, value: string): void {
  if (setting.type === 'choice') {
    void setAppValue(props.page, setting.key, value);
    return;
  }
  const current = selected(setting.key);
  const next = setting.options
    .map((option) => option.value)
    .filter((option) => (option === value ? !current.includes(option) : current.includes(option)));
  if (next.length >= setting.min) {
    void setAppValue(props.page, setting.key, next);
  }
}
</script>

<template>
  <div>
    <SettingRow
      v-for="setting in choices"
      :key="setting.key"
      :label="t(setting.label)"
      :hint="t(setting.hint)"
    >
      <SegmentedChoice
        :label="t(setting.label)"
        :options="setting.options"
        :selected="selected(setting.key)"
        @pick="pick(setting, $event)"
      />
    </SettingRow>
    <div class="switches">
      <SettingRow
        v-for="setting in switches"
        :key="setting.key"
        :label="t(setting.label)"
        :hint="t(setting.hint)"
      >
        <ToggleSwitch
          :on="page.values[setting.key] === true"
          :label="t(setting.label)"
          @change="setAppValue(page, setting.key, $event)"
        />
      </SettingRow>
    </div>
  </div>
</template>

<style scoped>
.switches {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  column-gap: 44px;
}
</style>
