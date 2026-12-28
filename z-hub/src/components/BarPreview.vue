<script setup lang="ts">
import { computed } from 'vue';
import { lookOf } from '@winz/ui';
import type { AppearanceConfig, SettingValue } from '@winz/ui';
import StartMark from './StartMark.vue';
import { t } from '../lib/locale';

const props = defineProps<{ look: AppearanceConfig; values: Record<string, SettingValue> }>();

const HEIGHTS: Record<string, number> = { compact: 30, standard: 34, roomy: 38 };
const LOADS: Record<string, number> = { cpu: 41, ram: 62, gpu: 27, net: 18 };
const APPS = ['#2f9e83', '#3478c6', '#6457b8'];

const edge = computed(() => String(props.values.edge ?? 'bottom'));
const vertical = computed(() => edge.value === 'left' || edge.value === 'right');
const height = computed(() => HEIGHTS[String(props.values.size)] ?? 34);
const usage = computed(() => (Array.isArray(props.values.usage) ? props.values.usage : []));
const pill = computed(() =>
  vertical.value ? { width: `${height.value + 6}px` } : { height: `${height.value}px` },
);
</script>

<template>
  <div
    class="preview"
    role="img"
    :aria-label="t('Xem thử vị trí các pill')"
    :class="[edge, { vertical, free: values.layout === 'free' }]"
    v-bind="lookOf(look)"
  >
    <div class="pills">
      <span class="winz-glass" :style="pill">
        <span v-if="values.weather === true && !vertical">27°</span>
        <span v-if="!vertical" class="quiet">{{ t('T2') }} 28/12</span>
        <b>20:46</b>
      </span>
      <span class="winz-glass" :style="pill">
        <StartMark :kind="String(values.startMark)" :size="18" />
        <i v-for="color in APPS" :key="color" class="app" :style="{ background: color }" />
        <b v-if="values.windowTitle === true && !vertical">theme.rs</b>
      </span>
      <span class="winz-glass" :style="pill">
        <template v-for="item in usage" :key="item">
          <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke-width="2.6">
            <circle cx="8" cy="8" r="6" stroke="var(--winz-line)" />
            <circle
              cx="8"
              cy="8"
              r="6"
              stroke="var(--winz-accent)"
              pathLength="100"
              :stroke-dasharray="`${LOADS[item] ?? 0} 100`"
              transform="rotate(-90 8 8)"
            />
          </svg>
          <b v-if="!vertical">{{ LOADS[item] ?? 0 }}%</b>
        </template>
      </span>
    </div>
  </div>
</template>

<style scoped>
.preview {
  position: relative;
  display: flex;
  flex: none;
  height: 176px;
  padding: 12px 14px;
  overflow: hidden;
  border-radius: 14px;
  background: url('../assets/wall.svg') center / cover;
  font-size: 12px;
}

.pills {
  display: flex;
  flex: 1;
  gap: 8px;
  justify-content: center;
  align-self: flex-end;
}

.preview.vertical {
  height: 244px;
}

.top .pills {
  align-self: flex-start;
}

.vertical .pills {
  flex: none;
  flex-direction: column;
  align-self: stretch;
}

.right {
  justify-content: flex-end;
}

.free .pills {
  justify-content: space-between;
}

.pills > span {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 0 12px;
  border-radius: 12px;
  white-space: nowrap;
}

.vertical .pills > span {
  flex-direction: column;
  gap: 4px;
  padding: 6px 0;
  font-size: 11px;
}

.vertical .app {
  width: 13px;
  height: 13px;
}

.app {
  width: 18px;
  height: 18px;
  border-radius: 6px;
}

.quiet {
  color: var(--winz-text-2);
}
</style>
