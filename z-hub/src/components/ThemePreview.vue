<script setup lang="ts">
import { computed } from 'vue';
import { lookOf } from '@winz/ui';
import type { AppearanceConfig, AppPage, HubModuleId } from '@winz/ui';
import IconGlyph from './IconGlyph.vue';
import StartMark from './StartMark.vue';
import { t } from '../lib/locale';

const props = defineProps<{ look: AppearanceConfig; pages: AppPage[] }>();

const APPS = ['#2f9e83', '#3478c6', '#6457b8', '#c65b72', '#c07f2c'];

const page = (id: HubModuleId) => props.pages.find((entry) => entry.id === id);
const bar = computed(() => lookOf(page('z-bar')?.ownAppearance ?? props.look));
const file = computed(() => lookOf(page('z-file')?.ownAppearance ?? props.look));
const mark = computed(() => String(page('z-bar')?.values.startMark ?? 'fold'));
</script>

<template>
  <div class="scene" role="img" :aria-label="t('Xem thử Z Bar và Z File')">
    <div class="files winz-panel" v-bind="file">
      <div class="top"><b>{{ t('Dự án') }}</b><i /><b>Z File</b></div>
      <div class="body">
        <div class="side"><i class="active" /><i /><i /><i /></div>
        <div class="grid">
          <IconGlyph v-for="index in 8" :key="index" name="folder" :size="46" :weight="1.2" />
        </div>
      </div>
    </div>
    <div class="tasks winz-panel" v-bind="bar">
      <div class="top"><b>Task Manager</b><b class="load">41%</b></div>
      <i class="chart" /><i class="active" /><i />
    </div>
    <div class="pills" v-bind="bar">
      <span class="winz-glass"><span class="quiet">{{ t('T2') }} 28/12</span><b>20:46</b></span>
      <span class="winz-glass">
        <StartMark :kind="mark" :size="21" />
        <i v-for="color in APPS" :key="color" class="app" :style="{ background: color }" />
        <b>theme.rs</b>
      </span>
      <span class="winz-glass"><i class="ring" /><b>41%</b><i class="ring" /><b>62%</b></span>
    </div>
  </div>
</template>

<style scoped>
.scene {
  position: relative;
  height: 300px;
  overflow: hidden;
  border-radius: 16px;
  background: url('../assets/wall.svg') center / cover;
  font-size: 12px;
}

i {
  display: block;
  height: 14px;
  border-radius: 5px;
  background: var(--winz-fill);
}

.active {
  height: 22px;
  border-radius: 7px;
  background: var(--winz-accent);
}

.top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.files {
  position: absolute;
  top: 20px;
  left: 6%;
  display: flex;
  flex-direction: column;
  gap: 10px;
  width: 58%;
  height: 206px;
  padding: 12px;
  border-radius: 14px;
}

.files .top i {
  flex: 1;
  height: 26px;
  border-radius: 8px;
}

.body {
  display: flex;
  gap: 14px;
}

.side {
  display: grid;
  align-content: start;
  gap: 8px;
  width: 104px;
}

.grid {
  display: grid;
  flex: 1;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 10px;
  justify-items: center;
  color: var(--winz-accent);
}

.grid svg {
  fill: color-mix(in srgb, var(--winz-accent) 34%, transparent);
}

.tasks {
  position: absolute;
  right: 6%;
  bottom: 70px;
  display: grid;
  gap: 9px;
  width: 220px;
  padding: 12px;
  border-radius: 14px;
}

.load {
  font-size: 18px;
}

.chart {
  height: 40px;
  border-radius: 10px;
}

.pills {
  position: absolute;
  right: 0;
  bottom: 14px;
  left: 0;
  display: flex;
  justify-content: center;
  gap: 8px;
}

.pills > span {
  display: flex;
  align-items: center;
  gap: 9px;
  height: 42px;
  padding: 0 15px;
  border-radius: 15px;
}

.app {
  width: 22px;
  height: 22px;
  border-radius: 7px;
}

.ring {
  width: 15px;
  height: 15px;
  border: 3px solid var(--winz-accent);
  border-radius: 8px;
  background: none;
}

.quiet {
  color: var(--winz-text-2);
}
</style>
