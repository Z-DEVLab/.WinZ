<script setup lang="ts">
import { computed } from 'vue';
import { lookOf, presetName, withPreset, WINZ_THEME_PRESETS } from '@winz/ui';
import type { AppearanceConfig, AppPage, GlassStyle } from '@winz/ui';
import { useHub } from '../composables/useHub';
import { GLASS_OPTIONS, glassName } from '../lib/glass';
import SegmentedChoice from './SegmentedChoice.vue';
import SettingRow from './SettingRow.vue';
import ToggleSwitch from './ToggleSwitch.vue';
import { t, tf } from '../lib/locale';

const props = defineProps<{ page: AppPage; shared: AppearanceConfig }>();
const { setOwnAppearance } = useHub();

const own = computed(() => props.page.ownAppearance);
const hint = computed(() =>
  own.value
    ? tf('Đang dùng theme riêng: {}', t(presetName(own.value)))
    : tf('Đang theo Z Hub: {}, kính {}', t(presetName(props.shared)), t(glassName(props.shared.glassStyle)).toLowerCase()),
);
</script>

<template>
  <SettingRow label="Sync Theme" :hint="hint">
    <template v-if="own">
      <div class="swatches" role="group" :aria-label="t('Theme riêng')">
        <button
          v-for="preset in WINZ_THEME_PRESETS"
          :key="preset.id"
          type="button"
          v-bind="lookOf(withPreset(own, preset))"
          :aria-label="t(preset.name)"
          :title="t(preset.name)"
          :aria-pressed="own.themePreset === preset.id"
          @click="setOwnAppearance(page, withPreset(own, preset))"
        />
      </div>
      <SegmentedChoice
        :label="t('Kiểu kính riêng')"
        :options="GLASS_OPTIONS"
        :selected="[own.glassStyle]"
        @pick="
          setOwnAppearance(page, { ...own, glassStyle: $event as GlassStyle })
        "
      />
    </template>
    <ToggleSwitch
      :on="own === null"
      :label="tf('Sync Theme cho {}', page.manifest.name)"
      @change="setOwnAppearance(page, $event ? null : { ...shared })"
    />
  </SettingRow>
</template>

<style scoped>
.swatches {
  display: flex;
  gap: 9px;
}

.swatches button {
  width: 28px;
  height: 28px;
  border-radius: 9px;
  background: linear-gradient(105deg, var(--winz-accent), var(--winz-gradient));
}

.swatches button[aria-pressed='true'] {
  outline: 2px solid var(--winz-accent);
  outline-offset: 2px;
}
</style>
