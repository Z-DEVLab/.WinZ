<script setup lang="ts">
import { computed } from 'vue';
import { lookOf, opacityFor, transparencyOf, withPreset, WINZ_THEME_PRESETS } from '@winz/ui';
import type { AppearanceConfig, GlassStyle, Language } from '@winz/ui';
import SegmentedChoice from '../components/SegmentedChoice.vue';
import SettingRow from '../components/SettingRow.vue';
import ThemePreview from '../components/ThemePreview.vue';
import ToggleSwitch from '../components/ToggleSwitch.vue';
import { useHub } from '../composables/useHub';
import { GLASS_OPTIONS } from '../lib/glass';
import { LANGUAGES, language, t, tf } from '../lib/locale';

const props = defineProps<{ look: AppearanceConfig }>();
const { modules, pages, editAppearance, setOwnAppearance, setLanguage } = useHub();

const transparency = computed(() => transparencyOf(props.look));
const behind = computed(() =>
  pages.value
    .filter(
      (page) =>
        !page.readsSettings &&
        modules.value.some((module) => module.id === page.id && module.status !== 'not-installed'),
    )
    .map((page) => page.manifest.name)
    .join(t(' và ')),
);
</script>

<template>
  <div class="view">
    <ThemePreview :look="look" :pages="pages" />

    <div class="themes" role="group" aria-label="Theme">
      <button
        v-for="preset in WINZ_THEME_PRESETS"
        :key="preset.id"
        type="button"
        v-bind="lookOf(withPreset(look, preset))"
        :aria-pressed="look.themePreset === preset.id"
        @click="editAppearance(withPreset(look, preset))"
      >
        <span class="sample"><i class="card" /><i class="line" /></span>
        <span class="name">{{ t(preset.name) }}</span>
      </button>
    </div>

    <div>
      <SettingRow :label="t('Kiểu kính')" :hint="t('Đổi Z Hub và mọi app đang bật Sync Theme')">
        <SegmentedChoice
          :label="t('Kiểu kính')"
          :options="GLASS_OPTIONS"
          :selected="[look.glassStyle]"
          @pick="
            editAppearance({ ...look, glassStyle: $event as GlassStyle })
          "
        />
      </SettingRow>
      <SettingRow
        label="Sync Theme"
        :hint="t('Tắt app nào thì app đó dùng theme riêng. Trong app cũng có công tắc này.')"
      >
        <span v-for="page in pages" :key="page.id" class="follow">
          {{ page.manifest.name }}
          <ToggleSwitch
            :on="page.ownAppearance === null"
            :label="`${page.manifest.name} theo theme chung`"
            @change="setOwnAppearance(page, $event ? null : { ...look })"
          />
        </span>
      </SettingRow>
      <SettingRow :label="t('Độ trong của kính')">
        <input
          type="range"
          min="0"
          max="100"
          :aria-label="t('Độ trong của kính')"
          :value="transparency"
          @input="
            editAppearance({
              ...look,
              glassOpacity: opacityFor(Number(($event.target as HTMLInputElement).value)),
            })
          "
        />
        <span class="percent">{{ transparency }}%</span>
      </SettingRow>
      <SettingRow :label="t('Ngôn ngữ')" :hint="t('Đổi cho mọi app WinZ')">
        <SegmentedChoice
          :label="t('Ngôn ngữ')"
          :options="LANGUAGES"
          :selected="[language]"
          @pick="setLanguage($event as Language)"
        />
      </SettingRow>
    </div>
    <p v-if="behind" class="note">
      {{ tf('Bản {} đang cài mới chỉ theo màu. Kiểu kính và Sync Theme sẽ chạy khi có bản WinZ mới.', behind) }}
    </p>
  </div>
</template>

<style scoped>
.themes {
  display: grid;
  grid-template-columns: repeat(8, minmax(0, 1fr));
  gap: 11px;
}

.themes button {
  display: grid;
  gap: 10px;
  padding: 8px 8px 12px;
  border-radius: 16px;
  background: rgb(var(--winz-tint));
  color: var(--winz-text);
  box-shadow: inset 0 0 0 1px var(--winz-line);
}

.themes button[aria-pressed='true'] {
  box-shadow: 0 0 0 2px var(--winz-accent);
}

.sample {
  position: relative;
  height: 62px;
  border-radius: 10px;
  background: color-mix(in srgb, var(--winz-accent) 26%, rgb(var(--winz-tint)));
}

.sample i {
  position: absolute;
}

.sample .card {
  top: 10px;
  left: 10px;
  width: 62%;
  height: 26px;
  border-radius: 8px;
  background: color-mix(in srgb, var(--winz-gradient) 46%, rgb(var(--winz-tint)));
}

.sample .line {
  right: 22%;
  bottom: 8px;
  left: 22%;
  height: 11px;
  border-radius: 5px;
  background: var(--winz-accent);
}

.name {
  padding: 0 4px;
  font-size: 13px;
  font-weight: 600;
}

.follow {
  display: flex;
  align-items: center;
  gap: 10px;
}

input {
  width: 260px;
}

.percent {
  width: 40px;
  text-align: right;
  font-variant-numeric: tabular-nums;
}

@media (max-width: 1080px) {
  .themes {
    grid-template-columns: repeat(4, minmax(0, 1fr));
  }
}
</style>
