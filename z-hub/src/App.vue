<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { HubModuleId } from '@winz/ui';
import IconGlyph from './components/IconGlyph.vue';
import { useHub } from './composables/useHub';
import AppsView from './views/AppsView.vue';
import AppView from './views/AppView.vue';
import ThemeView from './views/ThemeView.vue';
import { t, tf } from './lib/locale';

type PageId = 'apps' | 'theme' | HubModuleId;

const { appearance, followers, modules, notice, pages, connect } = useHub();

const current = ref<PageId>('apps');
const appPage = computed(() => pages.value.find((page) => page.id === current.value));
const title = computed(() => {
  if (current.value === 'apps') {
    return t('Ứng dụng');
  }
  return current.value === 'theme' ? t('Giao diện') : (appPage.value?.manifest.name ?? '');
});
const waiting = computed(() => modules.value.filter((module) => module.oldCopy).length);
const allInPlace = computed(() =>
  modules.value.every((module) => module.status !== 'not-installed' && !module.oldCopy),
);
const status = computed(() => {
  if (current.value === 'apps') {
    const missing = modules.value.filter((module) => module.status === 'not-installed').length;
    if (waiting.value) {
      return tf('{} app cần chuyển chỗ', waiting.value);
    }
    return missing ? tf('{} app chưa cài', missing) : t('Mọi app đã đúng chỗ');
  }
  if (current.value === 'theme') {
    const names = ['Z Hub', ...followers.value.map((page) => page.manifest.name)];
    const last = names.pop();
    return tf('Đã áp dụng cho {}', names.length ? tf('{} và {}', names.join(', '), last) : last);
  }
  return t('Đổi là áp dụng ngay');
});

const appIcon = (id: HubModuleId) => (id === 'z-bar' ? 'bar' : 'folder');
const running = (id: HubModuleId) =>
  modules.value.find((module) => module.id === id)?.status ?? 'not-installed';
const runText = computed(() => ({ running: t('Đang chạy'), stopped: t('Đã dừng'), 'not-installed': t('Chưa cài') }));

watch(current, () => {
  if (notice.value?.tone === 'success') {
    notice.value = null;
  }
});

const hubWindow = getCurrentWindow();

let disconnect: (() => void) | undefined;
let unmounted = false;

onMounted(async () => {
  const stop = await connect();
  if (unmounted) {
    stop();
  } else {
    disconnect = stop;
  }
});

onUnmounted(() => {
  unmounted = true;
  disconnect?.();
});
</script>

<template>
  <div class="hub">
    <nav aria-label="Z Hub">
      <div class="brand" data-tauri-drag-region>
        <svg width="30" height="30" viewBox="0 0 30 30" aria-hidden="true">
          <rect width="30" height="30" rx="9" fill="var(--winz-accent)" />
          <path
            d="M9 9.5h12L9 20.5h12"
            fill="none"
            stroke="var(--winz-on-accent)"
            stroke-width="3"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        Z Hub
      </div>
      <button
        type="button"
        :aria-current="current === 'apps' ? 'page' : undefined"
        @click="current = 'apps'"
      >
        <IconGlyph name="apps" />{{ t('Ứng dụng') }}
      </button>
      <button
        type="button"
        :aria-current="current === 'theme' ? 'page' : undefined"
        @click="current = 'theme'"
      >
        <IconGlyph name="brush" />{{ t('Giao diện') }}
      </button>
      <h2>{{ t('Cài đặt từng app') }}</h2>
      <button
        v-for="page in pages"
        :key="page.id"
        type="button"
        :aria-current="current === page.id ? 'page' : undefined"
        @click="current = page.id"
      >
        <IconGlyph :name="appIcon(page.id)" />
        <span class="grow">{{ page.manifest.name }}</span>
        <span class="run">{{ runText[running(page.id)] }}</span>
      </button>
    </nav>

    <main>
      <header data-tauri-drag-region>
        <h1 data-tauri-drag-region>{{ title }}</h1>
        <span class="state" role="status">
          <IconGlyph
            :name="current === 'apps' && !allInPlace ? 'move' : 'check'"
            :size="17"
            :weight="2.2"
          />{{ status }}
        </span>
        <button type="button" class="window" :aria-label="t('Thu nhỏ')" @click="hubWindow.minimize()">
          <IconGlyph name="minimize" :size="18" :weight="1.6" />
        </button>
        <button type="button" class="window" :aria-label="t('Đóng')" @click="hubWindow.close()">
          <IconGlyph name="close" :size="18" :weight="1.6" />
        </button>
      </header>
      <div v-if="notice" class="notice" :class="notice.tone" role="alert">
        <span>{{ notice.text }}</span>
        <button type="button" class="button" @click="notice = null">{{ t('Đã hiểu') }}</button>
      </div>
      <div :key="current" class="page">
        <AppsView v-if="current === 'apps'" @open="current = $event" />
        <template v-else-if="appearance">
          <ThemeView v-if="current === 'theme'" :look="appearance" />
          <AppView v-else-if="appPage" :page="appPage" :look="appearance" />
        </template>
      </div>
    </main>
  </div>
</template>

<style scoped>
.hub {
  display: flex;
  height: 100%;
  background: var(--winz-panel-bg);
}

nav {
  display: flex;
  flex: none;
  flex-direction: column;
  gap: 3px;
  width: 236px;
  padding: 18px 12px;
  border-right: 1px solid var(--winz-line);
}

.brand {
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 2px 10px 18px;
  font-size: 18px;
  font-weight: 600;
}

nav h2 {
  padding: 18px 13px 6px;
  color: var(--winz-text-2);
  font-size: 13px;
}

nav button {
  display: flex;
  align-items: center;
  gap: 12px;
  height: 44px;
  padding: 0 13px;
  border-radius: 12px;
}

nav button:hover {
  background: var(--winz-hover);
}

nav button[aria-current] {
  background: var(--winz-fill);
  font-weight: 600;
}

nav button[aria-current] svg {
  color: var(--winz-accent);
}

.grow {
  flex: 1;
}

.run {
  font-size: 12px;
  font-weight: 400;
}

main {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
}

header {
  display: flex;
  flex: none;
  align-items: center;
  gap: 4px;
  padding: 14px 14px 10px 28px;
}

h1 {
  flex: 1;
}

.state {
  display: flex;
  align-items: center;
  gap: 7px;
  margin-right: 14px;
  color: var(--winz-text-2);
  font-size: 13px;
}

.state svg {
  color: var(--winz-accent);
}

.window {
  display: grid;
  place-items: center;
  width: 38px;
  height: 38px;
  border-radius: 10px;
}

.window:hover {
  background: var(--winz-hover);
}

.notice {
  display: flex;
  flex: none;
  align-items: center;
  gap: 16px;
  margin: 0 28px 10px;
  padding: 10px 10px 10px 16px;
  border-radius: 12px;
  background: var(--winz-fill);
  box-shadow: inset 0 0 0 1px var(--winz-accent);
  user-select: text;
}

.notice.danger {
  box-shadow: inset 0 0 0 1px var(--winz-danger);
}

.notice span {
  flex: 1;
}

.page {
  flex: 1;
  min-height: 0;
  padding: 6px 28px 26px;
  overflow-y: auto;
  scrollbar-color: var(--winz-text-3) transparent;
  scrollbar-gutter: stable;
  scrollbar-width: thin;
}
</style>
