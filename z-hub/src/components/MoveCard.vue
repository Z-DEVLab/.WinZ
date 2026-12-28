<script setup lang="ts">
import { computed } from 'vue';
import type { HubModuleInfo, RelocateStep } from '@winz/ui';
import { useHub } from '../composables/useHub';
import IconGlyph from './IconGlyph.vue';
import { t, tf } from '../lib/locale';

const props = defineProps<{ module: HubModuleInfo }>();
const { moving, relocate } = useHub();

const ORDER: RelocateStep[] = ['stop', 'copy', 'verify', 'remove'];

const labels = computed<Record<RelocateStep, string>>(() => ({
  stop: tf('Tắt {}', props.module.name),
  copy: t('Chép sang thư mục mới'),
  verify: t('Kiểm tra đủ file'),
  remove: t('Xoá bản cũ'),
}));
const step = computed(() => moving[props.module.id]);
const done = (entry: RelocateStep) =>
  step.value !== undefined && ORDER.indexOf(entry) < ORDER.indexOf(step.value);
const version = (value: string | null | undefined) => (value ? tf('bản {}', value) : t('không rõ bản'));
</script>

<template>
  <section v-if="module.oldCopy" class="card move">
    <template v-if="module.oldCopy.conflict">
      <h3>{{ tf('Có hai bản {}', module.name) }}</h3>
      <p>
        {{ tf('Chỗ mới có {}. Chỗ cũ có {}:', version(module.version), version(module.oldCopy.version)) }}
        <code>{{ module.oldCopy.dir }}</code>
      </p>
      <p v-if="step" role="status">{{ labels[step] }}…</p>
      <div class="choice">
        <button
          type="button"
          class="button primary"
          :disabled="!!step"
          @click="relocate(module, 'use-new')"
        >
          {{ t('Giữ bản ở chỗ mới') }}
        </button>
        <span class="hint">{{ t('Bản ở chỗ cũ sẽ bị xoá hẳn.') }}</span>
      </div>
      <div class="choice">
        <button type="button" class="button" :disabled="!!step" @click="relocate(module, 'use-old')">
          {{ t('Dùng bản ở chỗ cũ') }}
        </button>
        <span class="hint">{{ t('Bản đang ở chỗ mới được giữ lại để quay về khi cần.') }}</span>
      </div>
    </template>
    <template v-else>
      <h3>{{ tf('Tìm thấy {} ở chỗ cũ', module.name) }}</h3>
      <p>
        <code>{{ module.oldCopy.dir }}</code>
      </p>
      <p>{{ t('Chuyển vào thư mục của Hub nhé?') }}</p>
      <ol>
        <li v-for="entry in ORDER" :key="entry" :aria-current="entry === step ? 'step' : undefined">
          <span class="box" :class="{ done: done(entry) }">
            <IconGlyph v-if="done(entry)" name="check" :size="15" :weight="3" />
          </span>
          {{ labels[entry] }}
        </li>
      </ol>
      <button type="button" class="button primary" :disabled="!!step" @click="relocate(module, 'move')">
        {{ step ? t('Đang chuyển…') : t('Chuyển vào đây') }}
      </button>
    </template>
  </section>
</template>

<style scoped>
.move {
  display: grid;
  gap: 12px;
  padding: 18px;
}

p {
  color: var(--winz-text-2);
}

ol {
  display: grid;
  gap: 10px;
  margin: 0;
  padding: 0;
  list-style: none;
}

li {
  display: flex;
  align-items: center;
  gap: 11px;
}

li[aria-current] {
  font-weight: 600;
}

.box {
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  border-radius: 8px;
  background: var(--winz-fill);
}

li[aria-current] .box {
  box-shadow: inset 0 0 0 2px var(--winz-accent);
}

.box.done {
  background: var(--winz-accent);
  color: var(--winz-on-accent);
}

.choice {
  display: grid;
  gap: 5px;
}
</style>
