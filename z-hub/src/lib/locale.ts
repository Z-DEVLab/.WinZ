import { ref } from 'vue';
import type { Language, SettingOption } from '@winz/ui';
import en from '../../../shared-rust/locales/en.json';

const TABLES: Record<Language, Record<string, string>> = { vi: {}, en };

export const LANGUAGES: SettingOption[] = [
  { value: 'vi', label: 'Tiếng Việt' },
  { value: 'en', label: 'English' },
];

export const language = ref<Language>('vi');

/** The Vietnamese text is the key, as in shared-rust/src/core/locale.core.rs. */
export function t(words: string): string {
  return TABLES[language.value][words] ?? words;
}

/** Like `t`, with every `{}` replaced by the next part. */
export function tf(words: string, ...parts: unknown[]): string {
  let next = 0;
  return t(words).replace(/\{\}/g, () => String(parts[next++] ?? ''));
}
