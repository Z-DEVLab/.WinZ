use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::OnceLock;
use std::time::Duration;
use winz_shared::{AppManifest, SettingValues};

pub const APP_ID: &str = "z-bar";
pub const MANIFEST: &str = include_str!("../../../shared-rust/apps/z-bar.json");

pub fn manifest() -> &'static AppManifest {
    static PARSED: OnceLock<AppManifest> = OnceLock::new();
    PARSED.get_or_init(|| {
        AppManifest::parse(MANIFEST).unwrap_or_else(|_| AppManifest {
            id: APP_ID.to_string(),
            name: "Z Bar".to_string(),
            description: String::new(),
            settings: Vec::new(),
        })
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Bottom,
    Top,
    Left,
    Right,
}

impl Edge {
    pub fn vertical(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartMark {
    Fold,
    Orbit,
    Gem,
    Bloom,
}

impl StartMark {
    pub fn from_key(key: &str) -> Self {
        match key {
            "orbit" => Self::Orbit,
            "gem" => Self::Gem,
            "bloom" => Self::Bloom,
            _ => Self::Fold,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Metric {
    Cpu,
    Ram,
    Gpu,
    Net,
    Disk,
}

impl Metric {
    pub const ALL: [Metric; 5] = [
        Metric::Cpu,
        Metric::Ram,
        Metric::Gpu,
        Metric::Net,
        Metric::Disk,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Metric::Cpu => "cpu",
            Metric::Ram => "ram",
            Metric::Gpu => "gpu",
            Metric::Net => "net",
            Metric::Disk => "disk",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarSettings {
    pub mark: StartMark,
    pub free: bool,
    pub edge: Edge,
    pub thickness: f32,
    pub usage: Vec<Metric>,
    pub window_title: bool,
    pub auto_hide: bool,
    pub hide_after: Duration,
    pub locked: bool,
    pub weather: bool,
}

impl BarSettings {
    pub fn from_values(stored: &SettingValues) -> Self {
        let values = manifest().resolve(stored);
        let text = |key: &str| values.get(key).and_then(Value::as_str).unwrap_or_default();
        let on = |key: &str| values.get(key).and_then(Value::as_bool).unwrap_or(false);
        let usage: Vec<&str> = values
            .get("usage")
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        Self {
            mark: StartMark::from_key(text("startMark")),
            free: text("layout") == "free",
            edge: match text("edge") {
                "top" => Edge::Top,
                "left" => Edge::Left,
                "right" => Edge::Right,
                _ => Edge::Bottom,
            },
            thickness: match text("size") {
                "compact" => 46.0,
                "roomy" => 54.0,
                _ => 50.0,
            },
            usage: Metric::ALL
                .into_iter()
                .filter(|metric| usage.contains(&metric.key()))
                .collect(),
            window_title: on("windowTitle"),
            auto_hide: on("autoHide"),
            hide_after: Duration::from_secs(text("hideAfter").parse().unwrap_or(3)),
            locked: on("lockPosition"),
            weather: on("weather"),
        }
    }

    pub fn radius(&self) -> f32 {
        (self.thickness * 0.35).clamp(16.0, 18.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn starts_like_the_approved_design() {
        let bar = BarSettings::from_values(&SettingValues::new());
        assert_eq!(bar.mark, StartMark::Fold);
        assert_eq!(bar.edge, Edge::Bottom);
        assert_eq!(bar.usage, [Metric::Cpu, Metric::Ram]);
        assert!(!bar.free && !bar.auto_hide && !bar.locked && !bar.weather && bar.window_title);
        assert!((bar.radius() - 17.5).abs() < 0.01);
    }

    #[test]
    fn understands_every_option_the_manifest_offers() {
        let with = |key: &str, value: Value| {
            BarSettings::from_values(&SettingValues::from([(key.to_string(), value)]))
        };
        assert_eq!(with("startMark", json!("bloom")).mark, StartMark::Bloom);
        assert_eq!(with("edge", json!("right")).edge, Edge::Right);
        assert!(with("layout", json!("free")).free);
        assert!(with("weather", json!(true)).weather);
        assert_eq!(
            with("usage", json!(["net", "gpu"])).usage,
            [Metric::Gpu, Metric::Net]
        );
        assert_eq!(with("hideAfter", json!("x")).hide_after.as_secs(), 3);
        for seconds in [1, 3, 5, 10] {
            let bar = with("hideAfter", json!(seconds.to_string()));
            assert_eq!(bar.hide_after.as_secs(), seconds);
        }
        for size in ["compact", "standard", "roomy"] {
            let radius = with("size", json!(size)).radius();
            assert!((16.0..=18.0).contains(&radius), "{size}");
        }
        let marks: Vec<_> = ["fold", "orbit", "gem", "bloom"]
            .iter()
            .map(|key| with("startMark", json!(key)).mark)
            .collect();
        assert_eq!(
            marks,
            [
                StartMark::Fold,
                StartMark::Orbit,
                StartMark::Gem,
                StartMark::Bloom
            ]
        );
    }
}
