//! Built from the same list of settings that Z Hub reads.
use crate::kit::Ui;
use serde_json::{json, Value};
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use winz_shared::{
    language, t, tf, AppManifest, AppSetting, AppearanceConfig, GlassStyle, Language, SettingKind,
    SettingValues, THEME_PRESETS,
};

pub const WIDTH: f32 = 390.0;
const PAD: f32 = 16.0;
const GAP: f32 = 12.0;
const HEAD: f32 = 58.0;

/// What a click on this page asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Choice {
    Set(&'static str, Value),
    Sync,
    Preset(usize),
    Glass(GlassStyle),
    Language(Language),
    Hub,
}

pub struct Page<'a> {
    pub manifest: &'static AppManifest,
    pub values: &'a SettingValues,
    pub config: &'a AppearanceConfig,
    pub synced: bool,
    pub hub: bool,
}

/// Draws one option of a setting itself; `false` means it cannot be chosen.
pub type Sample<'s, A> = &'s dyn Fn(&mut Ui<A>, Rect, &str, &str, bool) -> bool;

pub fn glass_name(style: GlassStyle) -> &'static str {
    match style {
        GlassStyle::Soft => t("Trong mờ"),
        GlassStyle::Flat => t("Phẳng"),
    }
}

/// Paints from `scroll` on and returns how high all of it is.
pub fn paint<A: Clone + From<Choice>>(
    ui: &mut Ui<A>,
    m: &Page,
    w: f32,
    scroll: f32,
    sample: Option<(&str, Sample<A>)>,
) -> f32 {
    ui.header(w, HEAD);
    head(ui, m, w);
    ui.p.clip(rect(0.0, HEAD, w, 1e5));
    let before = ui.hits.len();
    let high = content(ui, m, w, scroll, sample);
    ui.cut_hits(before, HEAD);
    ui.p.unclip();
    high
}

fn head<A: Clone + From<Choice>>(ui: &mut Ui<A>, m: &Page, w: f32) {
    let look = ui.look;
    let y = 12.0;
    ui.text(
        &tf("Cài đặt {}", &[&m.manifest.name]),
        rect(PAD, y, 200.0, 34.0),
        18.0,
        600,
        look.text,
    );
    if m.hub {
        ui.button(
            rect(w - PAD - 92.0, y, 92.0, 34.0),
            t("Mở Z Hub"),
            Choice::Hub.into(),
        );
    }
}

fn content<A: Clone + From<Choice>>(
    ui: &mut Ui<A>,
    m: &Page,
    w: f32,
    scroll: f32,
    sample: Option<(&str, Sample<A>)>,
) -> f32 {
    let look = ui.look;
    let inner = w - 2.0 * PAD;
    let mut y = HEAD + GAP - scroll;

    let theme = THEME_PRESETS
        .iter()
        .find(|p| p.accent_color.eq_ignore_ascii_case(&m.config.accent_color))
        .map_or(t("màu riêng"), |p| t(p.name));
    let glass = glass_name(m.config.glass_style).to_lowercase();
    let hint = if m.synced {
        tf("Đang theo Z Hub: {}, kính {}", &[&theme, &glass])
    } else {
        tf("Đang dùng theme riêng của {}", &[&m.manifest.name])
    };
    ui.switch_row(
        rect(PAD, y, inner, 54.0),
        "Sync Theme",
        &hint,
        m.synced,
        Choice::Sync.into(),
    );
    y += 54.0 + GAP;
    if !m.synced {
        y = own_look(ui, m, inner, y);
    }
    let head = rect(PAD, y, inner, 18.0);
    ui.text(t("Ngôn ngữ"), head, 13.0, 600, look.text);
    ui.right(t("Đổi cho mọi app WinZ"), head, 12.0, 400, look.faint);
    let languages = Language::ALL.map(|one| {
        let act = Choice::Language(one).into();
        (one.name(), one == language(), act)
    });
    ui.segments(rect(PAD, y + 25.0, inner, 38.0), &languages);
    y += 25.0 + 38.0 + GAP;
    for setting in &m.manifest.settings {
        y = one(ui, m, setting, inner, y, sample);
    }
    y + scroll - GAP + PAD
}

fn own_look<A: Clone + From<Choice>>(ui: &mut Ui<A>, m: &Page, inner: f32, y: f32) -> f32 {
    let look = ui.look;
    let read = |s: &str| Color::parse(s).unwrap_or(Color::WHITE);
    for (i, preset) in THEME_PRESETS.iter().enumerate() {
        let row = rect(PAD, y + (i / 4) as f32 * 66.0, inner, 58.0);
        let r = row.columns(4, 8.0)[i % 4];
        let on = preset
            .accent_color
            .eq_ignore_ascii_case(&m.config.accent_color);
        ui.p.fill(r, 11.0, read(preset.tint_color));
        let sample = rect(r.x + 5.0, r.y + 5.0, r.w - 10.0, 26.0);
        let colors = [
            (0.0, read(preset.accent_color)),
            (1.0, read(preset.gradient_color)),
        ];
        ui.p.fill_gradient(sample, 7.0, &colors, true);
        let (width, edge) = if on {
            (2.0, look.accent)
        } else {
            (1.0, look.line)
        };
        ui.p.stroke(r, 11.0, width, edge);
        let light = preset.theme == winz_shared::ThemeMode::Light;
        let ink = if light {
            Color::parse("#141a24")
        } else {
            Color::parse("#f3f6f7")
        };
        let words = rect(r.x, r.y + 34.0, r.w, 20.0);
        ui.center(t(preset.name), words, 12.0, 400, ink.unwrap_or(look.text));
        ui.hit(r, 11.0, Choice::Preset(i).into());
    }
    let y = y + 2.0 * 66.0 - 8.0 + GAP;
    let glass = [GlassStyle::Soft, GlassStyle::Flat].map(|style| {
        (
            glass_name(style),
            m.config.glass_style == style,
            Choice::Glass(style).into(),
        )
    });
    ui.segments(rect(PAD, y, inner, 38.0), &glass);
    y + 38.0 + GAP
}

fn one<A: Clone + From<Choice>>(
    ui: &mut Ui<A>,
    m: &Page,
    setting: &'static AppSetting,
    inner: f32,
    y: f32,
    sample: Option<(&str, Sample<A>)>,
) -> f32 {
    let look = ui.look;
    let key = setting.key.as_str();
    let value = m.values.get(key);
    let is = |option: &str| value.and_then(Value::as_str) == Some(option);
    if let SettingKind::Switch { .. } = &setting.kind {
        let on = value.and_then(Value::as_bool).unwrap_or(false);
        let r = rect(PAD, y, inner, 54.0);
        ui.switch_row(
            r,
            t(&setting.label),
            t(&setting.hint),
            on,
            Choice::Set(key, json!(!on)).into(),
        );
        return y + 54.0 + 8.0;
    }
    let head = rect(PAD, y, inner, 18.0);
    ui.text(t(&setting.label), head, 13.0, 600, look.text);
    let left = ui.width(t(&setting.label), 13.0, 600) + 12.0;
    let rest = rect(head.x + left, head.y, head.w - left, head.h);
    ui.right(t(&setting.hint), rest, 12.0, 400, look.faint);
    let y = y + 25.0;
    match &setting.kind {
        SettingKind::Choice { options, .. } => {
            if let Some((_, draw)) = sample.filter(|(name, _)| *name == key) {
                let cells = rect(PAD, y, inner, 52.0).columns(options.len(), 8.0);
                for (r, option) in cells.into_iter().zip(options) {
                    if draw(ui, r, key, &option.value, is(&option.value)) {
                        ui.hit(r, 12.0, Choice::Set(key, json!(option.value)).into());
                    }
                }
                return y + 52.0 + GAP;
            }
            let list: Vec<_> = options
                .iter()
                .map(|o| {
                    (
                        t(&o.label),
                        is(&o.value),
                        Choice::Set(key, json!(o.value)).into(),
                    )
                })
                .collect();
            ui.segments(rect(PAD, y, inner, 38.0), &list);
            y + 38.0 + GAP
        }
        SettingKind::Multi { options, min, .. } => {
            let chosen: Vec<&str> = value
                .and_then(Value::as_array)
                .map(|list| list.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            let list: Vec<_> = options
                .iter()
                .map(|o| {
                    let on = chosen.contains(&o.value.as_str());
                    let next = toggled(&chosen, &o.value, *min);
                    (t(&o.label), on, Choice::Set(key, json!(next)).into())
                })
                .collect();
            ui.segments(rect(PAD, y, inner, 38.0), &list);
            y + 38.0 + GAP
        }
        SettingKind::Switch { .. } => y,
    }
}

/// The list with one entry switched; the last ones stay on.
pub fn toggled(chosen: &[&str], option: &str, min: usize) -> Vec<String> {
    let mut out: Vec<String> = chosen.iter().map(|s| s.to_string()).collect();
    if let Some(at) = out.iter().position(|s| s == option) {
        if out.len() > min {
            out.remove(at);
        }
    } else {
        out.push(option.to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_option_cannot_be_switched_off() {
        assert_eq!(toggled(&["cpu", "ram"], "ram", 1), ["cpu"]);
        assert_eq!(toggled(&["cpu"], "cpu", 1), ["cpu"]);
        assert_eq!(toggled(&["cpu"], "net", 1), ["cpu", "net"]);
    }
}
