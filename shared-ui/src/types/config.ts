export type ThemeMode = 'dark' | 'light';

export type GlassStyle = 'soft' | 'flat';

export interface AppearanceConfig {
  theme: ThemeMode;
  themePreset: string;
  glassStyle: GlassStyle;
  tintColor: string;
  accentColor: string;
  gradientEnabled: boolean;
  gradientColor: string;
  glowEnabled: boolean;
  glowIntensity: number;
  glassOpacity: number;
  blurRadius: number;
  islandRadius: number;
  iconSize: number;
  fontFamily: string;
  reduceMotion: boolean;
}

export interface ThemePresetDefinition {
  id: string;
  name: string;
  theme: ThemeMode;
  tintColor: string;
  accentColor: string;
  gradientColor: string;
  onAccentColor: string;
}

export type RuntimeMode = 'try' | 'shell';

export interface WinZErrorPayload {
  code: string;
  message: string;
}

export const WINZ_LIMITS = {
  glassOpacity: { min: 0.22, max: 0.72, step: 0.005 },
  blurRadius: { min: 12, max: 40, step: 1 },
  islandRadius: { min: 16, max: 18, step: 1 },
  iconSize: { min: 18, max: 26, step: 1 },
  glowIntensity: { min: 0, max: 100, step: 5 },
} as const;

export const WINZ_THEME_PRESETS: ThemePresetDefinition[] = [
  {
    id: 'emerald',
    name: 'Emerald',
    theme: 'dark',
    tintColor: '#071b18',
    accentColor: '#34d399',
    gradientColor: '#5eead4',
    onAccentColor: '#04241c',
  },
  {
    id: 'midnight',
    name: 'Midnight',
    theme: 'dark',
    tintColor: '#0b1220',
    accentColor: '#60a5fa',
    gradientColor: '#38bdf8',
    onAccentColor: '#0b1a30',
  },
  {
    id: 'aurora',
    name: 'Aurora',
    theme: 'dark',
    tintColor: '#0d1128',
    accentColor: '#22d3ee',
    gradientColor: '#c084fc',
    onAccentColor: '#04222b',
  },
  {
    id: 'violet',
    name: 'Violet',
    theme: 'dark',
    tintColor: '#160d26',
    accentColor: '#a78bfa',
    gradientColor: '#e879f9',
    onAccentColor: '#1b0f33',
  },
  {
    id: 'sakura',
    name: 'Sakura',
    theme: 'dark',
    tintColor: '#260e1d',
    accentColor: '#f9a8d4',
    gradientColor: '#fdba9a',
    onAccentColor: '#3a0f26',
  },
  {
    id: 'crimson',
    name: 'Crimson',
    theme: 'dark',
    tintColor: '#280a11',
    accentColor: '#f87171',
    gradientColor: '#fb7185',
    onAccentColor: '#34090f',
  },
  {
    id: 'amber',
    name: 'Amber',
    theme: 'dark',
    tintColor: '#1f140a',
    accentColor: '#fbbf24',
    gradientColor: '#fb923c',
    onAccentColor: '#2b1a04',
  },
  {
    id: 'mist',
    name: 'Mist sáng',
    theme: 'light',
    tintColor: '#ebf1fa',
    accentColor: '#2563eb',
    gradientColor: '#38bdf8',
    onAccentColor: '#ffffff',
  },
];
