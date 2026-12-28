<script setup lang="ts">
import { computed } from 'vue';
import type { AppearanceConfig, AppPage } from '@winz/ui';
import BarPreview from '../components/BarPreview.vue';
import FilePreview from '../components/FilePreview.vue';
import SettingsForm from '../components/SettingsForm.vue';
import SyncThemeRow from '../components/SyncThemeRow.vue';
import TaskbarSection from '../components/TaskbarSection.vue';
import { useHub } from '../composables/useHub';
import { tf } from '../lib/locale';

const props = defineProps<{ page: AppPage; look: AppearanceConfig }>();
const { modules } = useHub();

const PREVIEWS = { 'z-bar': BarPreview, 'z-file': FilePreview };

const module = computed(() => modules.value.find((entry) => entry.id === props.page.id));
const note = computed(() => {
  if (props.page.readsSettings) {
    return '';
  }
  const { name } = props.page.manifest;
  return module.value?.status === 'not-installed'
    ? tf('Chưa cài {}. Anh cứ chọn trước, {} sẽ dùng các cài đặt này khi mở lần đầu.', name, name)
    : tf('Bản {} đang cài chưa đọc các cài đặt này. Anh cứ chọn trước, bản WinZ mới sẽ dùng ngay.', name);
});
</script>

<template>
  <div class="view">
    <component
      :is="PREVIEWS[page.id]"
      :look="page.ownAppearance ?? look"
      :values="page.values"
    />
    <p v-if="note" class="note">{{ note }}</p>
    <div>
      <SyncThemeRow :page="page" :shared="look" />
      <SettingsForm :page="page" />
    </div>
    <TaskbarSection v-if="page.id === 'z-bar' && module" :module="module" />
  </div>
</template>
