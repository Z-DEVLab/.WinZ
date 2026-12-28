<script setup lang="ts">
import { computed } from 'vue';
import { useHub } from '../composables/useHub';
import { language, t } from '../lib/locale';

const { log } = useHub();
const newestFirst = computed(() => [...log.value].reverse());
const time = (timestampMs: number) => new Date(timestampMs).toLocaleTimeString(language.value === 'vi' ? 'vi-VN' : 'en-GB');
</script>

<template>
  <details>
    <summary>{{ t('Nhật ký') }}</summary>
    <p v-if="!newestFirst.length" class="hint">{{ t('Việc mở, dừng, chuyển app sẽ được ghi ở đây.') }}</p>
    <ol v-else tabindex="0" :aria-label="t('Nhật ký')">
      <li v-for="entry in newestFirst" :key="entry.seq" :class="entry.level">
        <time>{{ time(entry.timestampMs) }}</time>
        <span>{{ entry.message }}</span>
      </li>
    </ol>
  </details>
</template>

<style scoped>
summary {
  width: fit-content;
  cursor: pointer;
}

ol {
  max-height: 210px;
  margin: 8px 0 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
  user-select: text;
  cursor: text;
}

li {
  display: flex;
  gap: 12px;
  padding: 3px 0;
  font-size: 13px;
}

time {
  flex: none;
  color: var(--winz-text-3);
  font-variant-numeric: tabular-nums;
}

li span {
  overflow-wrap: anywhere;
}

.warn span {
  color: var(--winz-warning);
}

.error span {
  color: var(--winz-danger);
}
</style>
