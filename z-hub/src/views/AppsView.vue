<script setup lang="ts">
import { computed, reactive } from 'vue';
import type { HubModuleId, HubModuleInfo } from '@winz/ui';
import IconGlyph from '../components/IconGlyph.vue';
import LogPanel from '../components/LogPanel.vue';
import MoveCard from '../components/MoveCard.vue';
import UpdatesSection from '../components/UpdatesSection.vue';
import { useHub } from '../composables/useHub';
import { errorMessage, hub } from '../lib/ipc';
import { t, tf } from '../lib/locale';

const emit = defineEmits<{ open: [id: HubModuleId] }>();
const { info, modules, moving, pages, refreshModules, fail } = useHub();

const APPS = {
  'z-bar': { icon: 'bar', color: '#2b7f8f' },
  'z-file': { icon: 'folder', color: '#2f9e83' },
} as const;

const busy = reactive<Partial<Record<HubModuleId, boolean>>>({});
const stuck = reactive<Partial<Record<HubModuleId, string>>>({});

const waiting = computed(() => modules.value.filter((module) => module.oldCopy));

function describe(module: HubModuleInfo): string {
  if (module.status === 'not-installed') {
    return tf('Chưa có {}.exe trong {}', module.id, module.installDir);
  }
  return t(pages.value.find((page) => page.id === module.id)?.manifest.description ?? '');
}

function statusText(module: HubModuleInfo): string {
  if (module.status === 'running') {
    return module.runtimeMode === 'try' ? t('Đang chạy thử') : t('Đang chạy');
  }
  return module.status === 'stopped' ? t('Đã dừng') : t('Chưa cài');
}

function placeText(module: HubModuleInfo): string {
  if (module.oldCopy) {
    return module.oldCopy.conflict ? t('Có hai bản') : t('Chờ chuyển vào');
  }
  return module.status === 'not-installed' ? t('Chưa cài') : t('Đúng chỗ');
}

async function toggle(module: HubModuleInfo, force = false): Promise<void> {
  busy[module.id] = true;
  delete stuck[module.id];
  try {
    if (module.status === 'running') {
      await hub.stop(module.id, force);
    } else {
      await hub.start(module.id);
    }
  } catch (error) {
    if (module.status === 'running' && module.id === 'z-file') {
      stuck[module.id] = errorMessage(error);
    } else {
      fail(error);
    }
  } finally {
    delete busy[module.id];
    await refreshModules().catch(fail);
  }
}
</script>

<template>
  <div class="view">
    <div>
      <div v-for="module in modules" :key="module.id" class="app">
        <span class="tile" :style="{ background: APPS[module.id].color }">
          <IconGlyph :name="APPS[module.id].icon" :size="30" :weight="1.9" />
        </span>
        <div class="about">
          <h2>{{ module.name }}</h2>
          <p class="hint">
            {{ describe(module) }}<template v-if="module.version">{{ tf(', bản {}', module.version) }}</template>
          </p>
        </div>
        <span class="status" :class="module.status"><i />{{ statusText(module) }}</span>
        <button type="button" class="button" @click="emit('open', module.id)">{{ t('Cài đặt') }}</button>
        <button
          type="button"
          class="button toggle"
          :class="{ primary: module.status !== 'running' }"
          :disabled="busy[module.id] || !!moving[module.id] || module.status === 'not-installed'"
          @click="toggle(module)"
        >
          {{ busy[module.id] ? t('Đợi chút…') : module.status === 'running' ? t('Dừng') : t('Mở') }}
        </button>
        <div v-if="stuck[module.id] && module.status === 'running'" class="stuck" role="alert">
          <p>{{ stuck[module.id] }}.</p>
          <button type="button" class="button danger" @click="toggle(module, true)">
            {{ t('Buộc dừng') }}
          </button>
        </div>
      </div>
    </div>

    <section class="places" :class="{ split: waiting.length }">
      <div>
        <h2>{{ t('Nơi đặt app') }}</h2>
        <p class="intro">
          {{ t('Mọi app nằm trong thư mục của Z Hub. Chưa có thư mục thì Hub tự tạo. Cài đặt của anh nằm riêng nên không bị ảnh hưởng.') }}
        </p>
        <ul class="card tree">
          <li>
            <IconGlyph class="accent" name="folder" :size="19" /><span>{{ info?.hubDir }}</span>
          </li>
          <li class="in"><IconGlyph name="apps" :size="19" /><span>z-hub.exe</span></li>
          <li class="in">
            <IconGlyph class="accent" name="folder" :size="19" /><span>.data\.app</span>
          </li>
          <li v-for="module in modules" :key="module.id" class="in deep">
            <IconGlyph :name="APPS[module.id].icon" :size="19" />
            <span>{{ module.name }}\{{ module.id }}.exe</span>
            <span
              class="hint"
              :class="{ accent: module.status !== 'not-installed' && !module.oldCopy }"
            >
              {{ placeText(module) }}
            </span>
          </li>
        </ul>
      </div>
      <div v-if="waiting.length" class="moves">
        <MoveCard v-for="module in waiting" :key="module.id" :module="module" />
      </div>
    </section>

    <UpdatesSection />
    <LogPanel />
  </div>
</template>

<style scoped>
.app {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px 16px;
  min-height: 88px;
  padding: 12px 0;
  border-bottom: 1px solid var(--winz-line);
}

.tile {
  display: grid;
  flex: none;
  place-items: center;
  width: 54px;
  height: 54px;
  border-radius: 16px;
  box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.35);
  color: #fff;
}

.about {
  flex: 1;
  min-width: 0;
}

.app h2 {
  font-size: 17px;
}

.status {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 124px;
}

.status i {
  width: 9px;
  height: 9px;
  border-radius: 5px;
  background: var(--winz-text-3);
}

.status.running i {
  background: var(--winz-accent);
}

.toggle {
  min-width: 96px;
}

.stuck {
  display: flex;
  flex: 1 0 100%;
  align-items: center;
  gap: 14px;
}

.stuck p {
  flex: 1;
}

.places.split {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 360px;
  gap: 28px;
}

.intro {
  max-width: 460px;
  margin: 6px 0 14px;
  color: var(--winz-text-2);
}

.tree {
  display: grid;
  gap: 9px;
  margin: 0;
  padding: 14px 18px;
  list-style: none;
}

.tree li {
  display: flex;
  align-items: center;
  gap: 10px;
}

.tree li > span:nth-of-type(1) {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}

.in {
  padding-left: 26px;
}

.deep {
  padding-left: 52px;
}

.accent {
  color: var(--winz-accent);
}

.moves {
  display: grid;
  gap: 14px;
  align-content: start;
}

@media (max-width: 1080px) {
  .places.split {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
