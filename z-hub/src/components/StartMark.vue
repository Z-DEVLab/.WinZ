<script setup lang="ts">
withDefaults(defineProps<{ kind: string; size?: number }>(), { size: 24 });

const FACETS = [
  ['12 2.5L20.2 7.25', 1],
  ['20.2 7.25L20.2 16.75', 0.78],
  ['20.2 16.75L12 21.5', 0.5],
  ['12 21.5L3.8 16.75', 0.34],
  ['3.8 16.75L3.8 7.25', 0.52],
  ['3.8 7.25L12 2.5', 0.8],
] as const;
const PETALS = [0, 72, 144, 216, 288];

const tone = (index: number) => (index % 2 ? 'var(--winz-gradient)' : 'var(--winz-accent)');
</script>

<template>
  <svg class="mark" :width="size" :height="size" viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <g v-if="kind === 'orbit'">
      <circle class="core" cx="12" cy="12" r="4" fill="var(--winz-accent)" />
      <g class="orbit">
        <path
          d="M12 3.2a8.8 8.8 0 0 1 8.8 8.8M12 20.8a8.8 8.8 0 0 1-8.8-8.8"
          stroke="color-mix(in srgb, var(--winz-gradient) 60%, transparent)"
          stroke-width="1.9"
          stroke-linecap="round"
        />
        <circle cx="20.8" cy="12" r="2.2" fill="var(--winz-gradient)" />
        <circle cx="3.2" cy="12" r="2.2" fill="var(--winz-accent)" />
      </g>
    </g>
    <g v-else-if="kind === 'gem'">
      <path
        v-for="([points, opacity], index) in FACETS"
        :key="points"
        class="facet"
        :d="`M12 12L${points}Z`"
        :fill="tone(index)"
        :opacity="opacity"
        :style="{ animationDelay: `${index * 0.16}s` }"
        stroke="rgb(var(--winz-tint))"
        stroke-width="0.7"
        stroke-linejoin="round"
      />
    </g>
    <g v-else-if="kind === 'bloom'">
      <g class="bloom">
        <path
          v-for="(angle, index) in PETALS"
          :key="angle"
          d="M12 12C6.8 9.6 7.2 3 10.3 1.9L12 3.5L13.7 1.9C16.8 3 17.2 9.6 12 12Z"
          :fill="tone(index)"
          :style="{ transform: `rotate(${angle}deg)` }"
          stroke="rgb(var(--winz-tint))"
          stroke-width="0.7"
        />
      </g>
      <circle cx="12" cy="12" r="2" fill="var(--winz-on-accent)" />
    </g>
    <g v-else>
      <path
        class="fold-back"
        d="M17.8 20H5.6C4.1 20 3.3 18.1 4.4 17L11.4 10L14 12.6L10.8 15.8H17.8a2.1 2.1 0 0 1 0 4.2Z"
        fill="var(--winz-gradient)"
        opacity="0.82"
      />
      <path
        class="fold-front"
        d="M6.2 4H18.4C19.9 4 20.7 5.9 19.6 7L12.6 14L10 11.4L13.2 8.2H6.2a2.1 2.1 0 0 1 0-4.2Z"
        fill="var(--winz-accent)"
        stroke="rgb(var(--winz-tint))"
        stroke-width="0.9"
        paint-order="stroke"
      />
      <path
        class="light"
        d="M6.2 6.1H17.5L6.5 17.9H17.8"
        stroke="#fff"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
        stroke-dasharray="7 60"
        stroke-dashoffset="8"
      />
    </g>
  </svg>
</template>

<style scoped>
.mark {
  display: block;
  flex: none;
  overflow: visible;
}

.mark * {
  transform-box: view-box;
  transform-origin: 12px 12px;
}

.light {
  opacity: 0;
}

button:hover .light {
  animation: light 1.5s ease-in-out infinite;
}

button:hover .fold-front {
  animation: fold-front 1.5s ease-in-out infinite;
}

button:hover .fold-back {
  animation: fold-back 1.5s ease-in-out infinite;
}

button:hover .orbit {
  animation: orbit 2.4s linear infinite;
}

button:hover .core {
  animation: beat 1.2s ease-in-out infinite alternate;
}

button:hover .facet {
  animation: shimmer 0.96s ease-in-out infinite alternate;
}

button:hover .bloom {
  animation: bloom 2.6s cubic-bezier(0.5, 0, 0.2, 1) infinite;
}

@keyframes light {
  0% {
    stroke-dashoffset: 8;
    opacity: 0;
  }
  12%,
  72% {
    opacity: 0.95;
  }
  84%,
  100% {
    stroke-dashoffset: -42;
    opacity: 0;
  }
}

@keyframes fold-front {
  45% {
    transform: translate(1.3px, -1.1px);
  }
}

@keyframes fold-back {
  45% {
    transform: translate(-1.3px, 1.1px);
  }
}

@keyframes orbit {
  to {
    transform: rotate(360deg);
  }
}

@keyframes beat {
  to {
    transform: scale(1.18);
  }
}

@keyframes shimmer {
  from {
    opacity: 1;
  }
  to {
    opacity: 0.32;
  }
}

@keyframes bloom {
  30% {
    transform: scale(0.6) rotate(14deg);
  }
  70%,
  100% {
    transform: rotate(72deg);
  }
}
</style>
