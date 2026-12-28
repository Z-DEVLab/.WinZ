<script setup lang="ts">
import { computed } from 'vue';
import { lookOf } from '@winz/ui';
import type { AppearanceConfig, SettingValue } from '@winz/ui';
import IconGlyph from './IconGlyph.vue';
import type { IconName } from './IconGlyph.vue';
import { t } from '../lib/locale';

const props = defineProps<{ look: AppearanceConfig; values: Record<string, SettingValue> }>();

const grid = computed(() => props.values.openView === 'grid');
const files = computed(() => {
  const withExtension = (name: string, extension: string) =>
    props.values.showExtensions === true ? name + extension : name;
  const list: { name: string; icon: IconName; hidden?: boolean }[] = [
    { name: t('Ảnh gốc'), icon: 'folder' },
    { name: withExtension(t('Vịnh lúc chiều'), '.png'), icon: 'image' },
    { name: withExtension(t('Ghi chú họp'), '.md'), icon: 'doc' },
  ];
  return props.values.showHidden === true
    ? [...list, { name: t('.cấu hình'), icon: 'folder' as const, hidden: true }]
    : list;
});
</script>

<template>
  <div class="preview" role="img" :aria-label="t('Xem thử cửa sổ Z File')">
    <div class="window winz-panel" v-bind="lookOf(look)">
      <div class="side"><i class="active" /><i /><i class="short" /></div>
      <div class="files" :class="{ grid }">
        <span v-for="file in files" :key="file.icon + file.name" :class="{ faint: file.hidden }">
          <IconGlyph :name="file.icon" :size="grid ? 52 : 22" :weight="1.5" />{{ file.name }}
        </span>
      </div>
      <div v-if="values.previewPane === true" class="pane"><i /></div>
    </div>
  </div>
</template>

<style scoped>
.preview {
  display: flex;
  flex: none;
  justify-content: center;
  height: 220px;
  padding: 20px;
  overflow: hidden;
  border-radius: 14px;
  background: url('../assets/wall.svg') center / cover;
}

.window {
  display: flex;
  gap: 14px;
  width: min(640px, 100%);
  padding: 14px;
  border-radius: 14px;
  font-size: 13px;
}

.side {
  display: grid;
  align-content: start;
  gap: 8px;
  width: 104px;
}

.side i {
  height: 14px;
  border-radius: 5px;
  background: var(--winz-fill);
}

.side .active {
  height: 24px;
  border-radius: 7px;
  background: var(--winz-accent);
}

.side .short {
  width: 82%;
}

.files {
  display: grid;
  flex: 1;
  align-content: start;
  gap: 12px;
  min-width: 0;
}

.files.grid {
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 10px;
}

.files span {
  display: flex;
  align-items: center;
  gap: 9px;
  min-width: 0;
}

.files.grid span {
  flex-direction: column;
  text-align: center;
}

.files svg {
  color: var(--winz-accent);
}

.faint {
  opacity: 0.6;
}

.pane {
  width: 140px;
  overflow: hidden;
  border-radius: 10px;
  background: var(--winz-fill);
}

.pane i {
  display: block;
  height: 96px;
  background: url('../assets/wall.svg') 66% 50% / cover;
}
</style>
