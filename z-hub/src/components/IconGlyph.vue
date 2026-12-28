<script setup lang="ts">
const PATHS = {
  apps: 'M5 5h5v5H5zM14 5h5v5h-5zM5 14h5v5H5zM16.5 13.5v6M13.5 16.5h6',
  brush:
    'M20 4L10 14M8.5 13.5a3 3 0 0 1 2 4C9.5 20 6 20.5 4 20c1.5-1 1-3 2-5a3 3 0 0 1 2.5-1.5z',
  bar: 'M3.5 14h17v5h-17zM3.5 5h17',
  folder:
    'M3.5 6.5a1.5 1.5 0 0 1 1.5-1.5h4l2.2 2.5H19A1.5 1.5 0 0 1 20.5 9v8.5A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5z',
  move: 'M4 18.5V6h5l2 2.5h9V12M12 17h8M17 14l3 3-3 3',
  check: 'M5 12.5l4.5 4.5L19 7.5',
  minimize: 'M6 12h12',
  close: 'M6 6l12 12M18 6L6 18',
  shield: 'M12 3.5l7.5 3v5.5c0 4.5-3.2 7.5-7.5 9-4.3-1.5-7.5-4.5-7.5-9V6.5z',
  image: 'M4 5h16v14H4zM4 16l5-5 4 4 2.5-2.5L20 17M15.5 8.5v.1',
  doc: 'M6 3.5h8l4 4V20.5H6zM14 3.5v4h4M9 12h6M9 15.5h6',
} as const;

export type IconName = keyof typeof PATHS;

withDefaults(defineProps<{ name: IconName; size?: number; weight?: number }>(), {
  size: 20,
  weight: 1.8,
});
</script>

<template>
  <svg
    :width="size"
    :height="size"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    :stroke-width="weight"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <path :d="PATHS[name]" />
  </svg>
</template>

<style scoped>
svg {
  flex: none;
}
</style>
