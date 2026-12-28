import type { GlassStyle, SettingOption } from '@winz/ui';

export const GLASS_OPTIONS: SettingOption[] = [
  { value: 'soft', label: 'Trong mờ' },
  { value: 'flat', label: 'Phẳng' },
];

export function glassName(style: GlassStyle): string {
  return GLASS_OPTIONS.find((option) => option.value === style)?.label ?? style;
}
