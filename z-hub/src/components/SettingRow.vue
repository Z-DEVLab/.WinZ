<script setup lang="ts">
defineProps<{ label: string; hint?: string }>();
</script>

<template>
  <div class="setting">
    <div class="text">
      <div>{{ label }}</div>
      <div v-if="hint" class="hint">{{ hint }}</div>
    </div>
    <slot />
  </div>
</template>

<style scoped>
.setting {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 8px 20px;
  min-height: 58px;
  padding: 9px 0;
  border-bottom: 1px solid var(--winz-line);
}

.text {
  flex: 1 1 200px;
  min-width: 0;
}
</style>
