use crate::core::config::{AppearanceConfig, ThemeMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePreset {
    pub id: &'static str,
    pub name: &'static str,
    pub theme: ThemeMode,
    pub tint_color: &'static str,
    pub accent_color: &'static str,
    pub gradient_color: &'static str,
    pub on_accent_color: &'static str,
}

const fn dark(
    id: &'static str,
    name: &'static str,
    tint_color: &'static str,
    accent_color: &'static str,
    gradient_color: &'static str,
    on_accent_color: &'static str,
) -> ThemePreset {
    ThemePreset {
        id,
        name,
        theme: ThemeMode::Dark,
        tint_color,
        accent_color,
        gradient_color,
        on_accent_color,
    }
}

pub const THEME_PRESETS: [ThemePreset; 8] = [
    dark(
        "emerald", "Emerald", "#071b18", "#34d399", "#5eead4", "#04241c",
    ),
    dark(
        "midnight", "Midnight", "#0b1220", "#60a5fa", "#38bdf8", "#0b1a30",
    ),
    dark(
        "aurora", "Aurora", "#0d1128", "#22d3ee", "#c084fc", "#04222b",
    ),
    dark(
        "violet", "Violet", "#160d26", "#a78bfa", "#e879f9", "#1b0f33",
    ),
    dark(
        "sakura", "Sakura", "#260e1d", "#f9a8d4", "#fdba9a", "#3a0f26",
    ),
    dark(
        "crimson", "Crimson", "#280a11", "#f87171", "#fb7185", "#34090f",
    ),
    dark("amber", "Amber", "#1f140a", "#fbbf24", "#fb923c", "#2b1a04"),
    ThemePreset {
        id: "mist",
        name: "Mist sáng",
        theme: ThemeMode::Light,
        tint_color: "#ebf1fa",
        accent_color: "#2563eb",
        gradient_color: "#38bdf8",
        on_accent_color: "#ffffff",
    },
];

pub fn theme_preset(id: &str) -> Option<&'static ThemePreset> {
    THEME_PRESETS.iter().find(|preset| preset.id == id)
}

impl AppearanceConfig {
    pub fn with_preset(mut self, preset: &ThemePreset) -> Self {
        self.theme = preset.theme;
        self.theme_preset = preset.id.to_string();
        self.tint_color = preset.tint_color.to_string();
        self.accent_color = preset.accent_color.to_string();
        self.gradient_color = preset.gradient_color.to_string();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_look_is_the_first_preset() {
        let look = AppearanceConfig::default();
        assert_eq!(look.clone().with_preset(&THEME_PRESETS[0]), look);
    }

    #[test]
    fn a_preset_changes_colours_and_keeps_the_glass() {
        let look = AppearanceConfig {
            glass_opacity: 0.6,
            ..AppearanceConfig::default()
        };
        let mist = look.with_preset(theme_preset("mist").expect("mist"));
        assert_eq!(mist.theme, ThemeMode::Light);
        assert_eq!(mist.accent_color, "#2563eb");
        assert!((mist.glass_opacity - 0.6).abs() < f32::EPSILON);
        assert_eq!(mist.clone().sanitized(), mist);
    }
}
