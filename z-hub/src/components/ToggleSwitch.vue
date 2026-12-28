<script setup lang="ts">
defineProps<{ on: boolean; label: string; disabled?: boolean }>();
const emit = defineEmits<{ change: [on: boolean] }>();
</script>

<template>
  <button
    type="button"
    class="toggle"
    role="switch"
    :aria-checked="on"
    :aria-label="label"
    :disabled="disabled"
    @click="emit('change', !on)"
  >
    <i />
  </button>
</template>

<style scoped>
.toggle {
  position: relative;
  flex: none;
  width: 46px;
  height: 26px;
  border-radius: 9px;
  background: color-mix(in srgb, var(--winz-text) 26%, transparent);
  transition: background-color 0.2s;
}

.toggle[aria-checked='true'] {
  background: var(--winz-accent);
}

i {
  position: absolute;
  top: 3px;
  left: 3px;
  width: 20px;
  height: 20px;
  border-radius: 6px;
  background: #fff;
  box-shadow: 0 1px 3px rgba(6, 20, 28, 0.35);
  transition: transform 0.28s var(--winz-ease-spring);
}

.toggle[aria-checked='true'] i {
  transform: translateX(20px);
}
</style>
