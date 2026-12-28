//! From the appearance shared by all WinZ apps to the colours of the bar.
use smooth_compose::Skin;
use smooth_shapes::color::{rgb, Color};
use winz_shared::{AppearanceConfig, GlassStyle, ThemeMode, THEME_PRESETS};

#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub dark: bool,
    pub text: Color,
    pub dim: Color,
    pub faint: Color,
    pub hover: Color,
    pub fill: Color,
    /// Headers and footers: darker than the panel they belong to.
    pub deep: Color,
    /// Fields and lists let into a panel.
    pub well: Color,
    /// The light on the upper side of what stands out.
    pub shine: Color,
    pub line: Color,
    pub accent: Color,
    pub second: Color,
    pub on_accent: Color,
    pub tint: Color,
    pub warn: Color,
    pub bad: Color,
    pub on_bad: Color,
    pub bar: Skin,
    pub panel: Skin,
    pub shadow: f32,
    pub reduce_motion: bool,
}

/// One see-through colour on top of another, as a single one.
fn over(top: Color, under: Color) -> Color {
    let a = top.a + under.a * (1.0 - top.a);
    if a <= 0.0 {
        return top;
    }
    let k = top.a / a;
    under.mix(top, k).alpha(a)
}

impl Look {
    pub fn new(config: &AppearanceConfig) -> Self {
        let dark = config.theme == ThemeMode::Dark;
        let fallback = &THEME_PRESETS[0];
        let read = |value: &str, other: &str| {
            Color::parse(value)
                .or_else(|| Color::parse(other))
                .unwrap_or(Color::WHITE)
        };
        let accent = read(&config.accent_color, fallback.accent_color);
        let second = if config.gradient_enabled {
            read(&config.gradient_color, fallback.gradient_color)
        } else {
            accent
        };
        let tint = read(&config.tint_color, fallback.tint_color);
        let on_accent = THEME_PRESETS
            .iter()
            .find(|preset| {
                preset
                    .accent_color
                    .eq_ignore_ascii_case(&config.accent_color)
            })
            .and_then(|preset| Color::parse(preset.on_accent_color))
            .unwrap_or_else(|| {
                let ink = rgb(0x0b1420);
                if ink.contrast(accent) > Color::WHITE.contrast(accent) {
                    ink
                } else {
                    Color::WHITE
                }
            });

        let ink = rgb(0x142850);
        let veil = |a: f32, light: f32| {
            if dark {
                Color::WHITE.alpha(a)
            } else {
                ink.alpha(light)
            }
        };
        let line = veil(0.13, 0.14);
        let soft = config.glass_style == GlassStyle::Soft;
        // The same scale as the slider of Z Hub: 0.22 is the clearest glass, 0.72 the densest.
        let body = 0.73 + (config.glass_opacity.clamp(0.22, 0.72) - 0.22) * 0.58;
        let near = tint.mix(accent, 0.34);
        let far = tint.mix(second, 0.32);
        // Large areas stay calm, so that the accent belongs to what matters.
        let (calm, calm_far) = (tint.mix(accent, 0.13), tint.mix(second, 0.08));
        let shade = |a: f32| {
            if dark {
                tint.mix(Color::BLACK, 0.45).alpha(a)
            } else {
                Color::WHITE.alpha(a)
            }
        };
        let glass = |stops: [(f32, Color, f32); 3], under: f32| {
            stops
                .into_iter()
                .map(|(at, color, a)| (at, over(color.alpha(a.min(0.97)), shade(under))))
                .collect::<Vec<_>>()
        };
        let even = |a: f32| [(0.0, tint, a), (0.5, tint, a), (1.0, tint, a)];
        let thin = body / 0.84;
        let (bar, panel) = match (soft, dark) {
            (true, true) => (
                glass(
                    [
                        (0.0, near, 0.34 * thin),
                        (0.5, tint, 0.40 * thin),
                        (1.0, far, 0.36 * thin),
                    ],
                    0.54,
                ),
                glass(
                    [
                        (0.0, calm, 0.80 * body),
                        (0.5, tint.mix(accent, 0.07), 0.82 * body),
                        (1.0, calm_far, 0.80 * body),
                    ],
                    0.60,
                ),
            ),
            (true, false) => (
                glass(even(0.60 * thin), 0.46),
                glass(even(0.9 * body), 0.34),
            ),
            (false, _) => (glass(even(0.86), 0.0), glass(even(body + 0.06), 0.0)),
        };
        let rim = if soft {
            (
                accent.mix(Color::WHITE, 0.25).alpha(0.56),
                accent.alpha(0.26),
            )
        } else {
            (Color::WHITE.alpha(if dark { 0.22 } else { 0.8 }), line)
        };
        let skin = |tint_stops: Vec<(f32, Color)>| Skin {
            tint: tint_stops,
            rim,
            solid: tint,
            saturation: if dark { 1.6 } else { 1.4 },
        };
        Self {
            dark,
            text: rgb(if dark { 0xf3f6f7 } else { 0x141a24 }),
            dim: rgb(if dark { 0xc9d2d6 } else { 0x38435a }),
            faint: rgb(if dark { 0xa3afb5 } else { 0x4e5a70 }),
            hover: veil(0.10, 0.09),
            fill: veil(0.075, 0.07),
            deep: if dark {
                tint.mix(Color::BLACK, 0.5).alpha(0.62)
            } else {
                tint.mix(accent, 0.16).alpha(0.72)
            },
            well: if dark {
                tint.mix(Color::BLACK, 0.55).alpha(0.42)
            } else {
                ink.alpha(0.055)
            },
            shine: Color::WHITE.alpha(if dark { 0.09 } else { 0.75 }),
            line,
            accent,
            second,
            on_accent,
            tint,
            warn: rgb(if dark { 0xfbbf24 } else { 0x92600a }),
            bad: rgb(if dark { 0xfca5a5 } else { 0xb91c1c }),
            on_bad: rgb(if dark { 0x3b0a0a } else { 0xffffff }),
            bar: skin(bar),
            panel: skin(panel),
            shadow: if soft { 0.62 } else { 0.72 },
            reduce_motion: config.reduce_motion,
        }
    }

    /// Calm, then a warning, then alarm.
    pub fn level(&self, percent: f32) -> Color {
        if percent >= 90.0 {
            self.bad
        } else if percent >= 75.0 {
            self.warn
        } else {
            self.accent
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looks() -> Vec<(String, Look)> {
        let mut out = Vec::new();
        for preset in &THEME_PRESETS {
            for glass_style in [GlassStyle::Soft, GlassStyle::Flat] {
                for glass_opacity in [0.22, 0.41, 0.72] {
                    let config = AppearanceConfig {
                        glass_style,
                        glass_opacity,
                        ..AppearanceConfig::default().with_preset(preset)
                    };
                    let name = format!("{} {glass_style:?} {glass_opacity}", preset.id);
                    out.push((name, Look::new(&config)));
                }
            }
        }
        out
    }

    /// The glass over a black and over a white window.
    fn seen(glass: Color, behind: Color) -> Color {
        over(glass, behind)
    }

    #[test]
    fn words_stay_readable_on_every_theme() {
        for (name, look) in looks() {
            for (_, glass) in look.panel.tint.iter().chain(&look.bar.tint) {
                for behind in [rgb(0x000000), rgb(0xffffff)] {
                    let ground = seen(*glass, behind);
                    let contrast = look.text.contrast(ground);
                    assert!(contrast >= 4.5, "{name}: {contrast}");
                    let dim = look.dim.contrast(ground);
                    assert!(dim >= 3.0, "{name}: {dim} for quiet words");
                }
            }
            assert!(look.on_accent.contrast(look.accent) >= 4.5, "{name}");
        }
    }

    #[test]
    fn soft_glass_shows_more_than_flat_and_keeps_the_theme() {
        let base = AppearanceConfig::default();
        let soft = Look::new(&base);
        let flat = Look::new(&AppearanceConfig {
            glass_style: GlassStyle::Flat,
            ..base
        });
        assert!(soft.bar.tint[1].1.a < flat.bar.tint[1].1.a);
        let left = soft.bar.tint[0].1;
        assert!(
            left.g > left.r && left.g > left.b * 0.9,
            "emerald stays green"
        );
    }

    #[test]
    fn the_slider_changes_how_much_shows_through() {
        let with = |glass_opacity| {
            Look::new(&AppearanceConfig {
                glass_opacity,
                ..AppearanceConfig::default()
            })
        };
        assert!(with(0.22).panel.tint[1].1.a < with(0.41).panel.tint[1].1.a);
        assert!(with(0.22).bar.tint[1].1.a < with(0.72).bar.tint[1].1.a);
    }

    #[test]
    fn headers_are_darker_than_their_panel_and_still_readable() {
        for (name, look) in looks() {
            for (_, glass) in &look.panel.tint {
                for behind in [rgb(0x000000), rgb(0xffffff)] {
                    let panel = seen(*glass, behind);
                    let head = over(look.deep, panel);
                    // Clear light glass takes the colour of what is behind it.
                    if look.dark || behind != rgb(0x000000) {
                        assert!(head.luminance() < panel.luminance(), "{name}");
                    }
                    assert!(look.text.contrast(head) >= 4.5, "{name}");
                    assert!(look.dim.contrast(head) >= 3.0, "{name}");
                    assert!(head.alpha(1.0) != Color::BLACK, "{name}");
                }
            }
        }
    }

    #[test]
    fn no_glass_is_pure_black() {
        for (name, look) in looks() {
            for skin in [&look.bar, &look.panel] {
                assert!(
                    skin.tint.iter().all(|(_, c)| c.alpha(1.0) != Color::BLACK),
                    "{name}"
                );
                assert!(skin.solid != Color::BLACK, "{name}");
            }
        }
    }
}
