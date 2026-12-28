import { WINZ_LIMITS, WINZ_THEME_PRESETS } from '../types/config';
import type { AppearanceConfig, ThemePresetDefinition } from '../types/config';

export interface LookAttributes {
  'data-look': 'dark' | 'light';
  'data-glass': 'soft' | 'flat';
  style: Record<string, string>;
}

const HEX_COLOR = /^#[0-9a-f]{6}$/i;

function triplet(hex: string): string {
  return [1, 3, 5].map((at) => Number.parseInt(hex.slice(at, at + 2), 16)).join(', ');
}

function readableOn(hex: string): string {
  const [r = 0, g = 0, b = 0] = [1, 3, 5].map((at) => Number.parseInt(hex.slice(at, at + 2), 16));
  return r * 0.299 + g * 0.587 + b * 0.114 > 140 ? '#0b1420' : '#ffffff';
}

export function withPreset(
  config: AppearanceConfig,
  preset: ThemePresetDefinition,
): AppearanceConfig {
  return {
    ...config,
    theme: preset.theme,
    themePreset: preset.id,
    tintColor: preset.tintColor,
    accentColor: preset.accentColor,
    gradientColor: preset.gradientColor,
  };
}

export function presetName(config: AppearanceConfig): string {
  return WINZ_THEME_PRESETS.find((preset) => preset.id === config.themePreset)?.name ?? 'Tự chọn';
}

export function transparencyOf(config: AppearanceConfig): number {
  const { min, max } = WINZ_LIMITS.glassOpacity;
  const opacity = Math.min(max, Math.max(min, config.glassOpacity));
  return Math.round(((max - opacity) / (max - min)) * 100);
}

export function opacityFor(transparency: number): number {
  const { min, max } = WINZ_LIMITS.glassOpacity;
  const share = Math.min(100, Math.max(0, transparency)) / 100;
  return Number((max - share * (max - min)).toFixed(3));
}

export function lookOf(config: AppearanceConfig): LookAttributes {
  const fallback =
    WINZ_THEME_PRESETS.find((preset) => preset.theme === config.theme) ?? WINZ_THEME_PRESETS[0]!;
  const color = (value: string, other: string) => (HEX_COLOR.test(value) ? value : other);
  const accent = color(config.accentColor, fallback.accentColor);
  const gradient = config.gradientEnabled
    ? color(config.gradientColor, fallback.gradientColor)
    : accent;
  const preset = WINZ_THEME_PRESETS.find((entry) => entry.accentColor === accent.toLowerCase());
  return {
    'data-look': config.theme,
    'data-glass': config.glassStyle,
    style: {
      '--winz-accent': accent,
      '--winz-gradient': gradient,
      '--winz-tint': triplet(color(config.tintColor, fallback.tintColor)),
      '--winz-on-accent': preset?.onAccentColor ?? readableOn(accent),
      '--winz-opacity': (1.02 - transparencyOf(config) * 0.0029).toFixed(3),
    },
  };
}

export function applyAppearanceTokens(config: AppearanceConfig): void {
  const root = document.documentElement;
  const look = lookOf(config);
  root.dataset.look = look['data-look'];
  root.dataset.glass = look['data-glass'];
  root.dataset.reduceMotion = String(config.reduceMotion);
  for (const [name, value] of Object.entries(look.style)) {
    root.style.setProperty(name, value);
  }
  root.style.setProperty('--winz-font-sans', config.fontFamily);
}
