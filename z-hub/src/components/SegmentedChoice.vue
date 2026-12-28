<script setup lang="ts">
import type { SettingOption } from '@winz/ui';
import { t } from '../lib/locale';
import StartMark from './StartMark.vue';

const MARK = 'mark-';

defineProps<{ label: string; options: SettingOption[]; selected: string[] }>();
const emit = defineEmits<{ pick: [value: string] }>();

const markOf = (option: SettingOption) =>
  option.icon?.startsWith(MARK) ? option.icon.slice(MARK.length) : null;
</script>

<template>
  <div class="segments" role="group" :aria-label="label">
    <button
      v-for="option in options"
      :key="option.value"
      type="button"
      :class="{ mark: markOf(option) }"
      :aria-pressed="selected.includes(option.value)"
      :aria-label="t(option.label)"
      :title="markOf(option) ? t(option.label) : undefined"
      @click="emit('pick', option.value)"
    >
      <StartMark v-if="markOf(option)" :kind="markOf(option)!" />
      <template v-else>{{ t(option.label) }}</template>
    </button>
  </div>
</template>

<style scoped>
.segments {
  display: flex;
  flex: none;
  gap: 3px;
  padding: 3px;
  border-radius: 12px;
  background: var(--winz-fill);
}

button {
  height: 34px;
  padding: 0 13px;
  border-radius: 9px;
  font-size: 13px;
  white-space: nowrap;
}

button:hover {
  background: var(--winz-hover);
}

button[aria-pressed='true'] {
  background: var(--winz-accent);
  color: var(--winz-on-accent);
}

button.mark {
  display: grid;
  place-items: center;
  width: 52px;
  height: 38px;
  padding: 0;
}

button.mark[aria-pressed='true'] {
  background: var(--winz-fill);
  box-shadow: inset 0 0 0 2px var(--winz-accent);
}
</style>
