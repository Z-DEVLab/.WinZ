//! The words of all WinZ apps. The Vietnamese text is the key; `locales/<language>.json` holds the
//! others, and Z Hub reads the same files. What has no translation stays Vietnamese.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Vi,
    En,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::Vi, Language::En];

    pub fn name(self) -> &'static str {
        match self {
            Language::Vi => "Tiếng Việt",
            Language::En => "English",
        }
    }
}

/// `%APPDATA%\WinZ\shared\general.json`: what is the same in all apps besides the look.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GeneralSettings {
    pub language: Language,
}

static NOW: AtomicU8 = AtomicU8::new(Language::Vi as u8);

pub fn set_language(language: Language) {
    NOW.store(language as u8, Ordering::Relaxed);
}

pub fn language() -> Language {
    if NOW.load(Ordering::Relaxed) == Language::En as u8 {
        Language::En
    } else {
        Language::Vi
    }
}

fn table(language: Language) -> Option<&'static HashMap<String, String>> {
    static EN: OnceLock<HashMap<String, String>> = OnceLock::new();
    match language {
        Language::Vi => None,
        Language::En => Some(EN.get_or_init(|| {
            serde_json::from_str(include_str!("../../locales/en.json")).unwrap_or_default()
        })),
    }
}

pub fn translate(words: &str, language: Language) -> &str {
    table(language)
        .and_then(|table| table.get(words))
        .map_or(words, String::as_str)
}

/// The words in the language of the user.
pub fn t(words: &str) -> &str {
    translate(words, language())
}

/// Like `t`, with every `{}` replaced by the next part.
pub fn tf(words: &str, parts: &[&dyn Display]) -> String {
    fill(t(words), parts)
}

fn fill(words: &str, parts: &[&dyn Display]) -> String {
    let mut parts = parts.iter();
    let mut out = String::new();
    for (i, piece) in words.split("{}").enumerate() {
        if i > 0 {
            if let Some(part) = parts.next() {
                out.push_str(&part.to_string());
            }
        }
        out.push_str(piece);
    }
    out
}

/// "2,4" or "2.4".
pub fn decimal(value: f64, digits: usize) -> String {
    let text = format!("{value:.digits$}");
    match language() {
        Language::Vi => text.replace('.', ","),
        Language::En => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    #[test]
    fn unknown_words_stay_as_they_are() {
        assert_eq!(translate("Z Bar", Language::En), "Z Bar");
        assert_eq!(translate("Đóng", Language::Vi), "Đóng");
        assert_eq!(translate("Đóng", Language::En), "Close");
        assert_eq!(fill("{} of {}", &[&3, &"x"]), "3 of x");
    }

    fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("source folder").flatten() {
            let path = entry.path();
            if path.is_dir() {
                sources(&path, out);
            } else if path
                .extension()
                .is_some_and(|ext| ["rs", "vue", "ts"].iter().any(|e| ext == *e))
            {
                out.push(path);
            }
        }
    }

    /// The text of every `t("…")` and `tf("…")`, with either kind of quotes.
    fn wanted(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        for call in ["t(", "tf("] {
            for (at, _) in text.match_indices(call) {
                let before = text[..at].chars().next_back();
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let rest = text[at + call.len()..].trim_start();
                let Some(quote) = rest.chars().next().filter(|c| "\"'".contains(*c)) else {
                    continue;
                };
                let mut skip = false;
                let end = rest[1..].find(|c| {
                    let last = c == quote && !skip;
                    skip = c == '\\' && !skip;
                    last
                });
                if let Some(end) = end {
                    let raw = &rest[1..=end];
                    let plain = serde_json::from_str(&format!("\"{raw}\""));
                    out.push(plain.unwrap_or_else(|_| raw.to_string()));
                }
            }
        }
        out
    }

    #[test]
    fn everything_the_apps_say_is_translated() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut files = Vec::new();
        for dir in [
            "shared-glass/src",
            "z-bar/src",
            "z-file/src",
            "z-hub/src",
            "z-hub/src-tauri/src",
        ] {
            sources(&root.join(dir), &mut files);
        }
        files.push(root.join("shared-rust/src/core/hotkey.core.rs"));
        let en = table(Language::En).expect("English");
        let mut missing = Vec::new();
        for file in files {
            let text = std::fs::read_to_string(&file).expect("source file");
            for words in wanted(&text) {
                let holes = |s: &str| s.matches("{}").count();
                match en.get(&words) {
                    Some(other) if holes(other) == holes(&words) => {}
                    _ => missing.push(words),
                }
            }
        }
        for app in ["z-bar", "z-file"] {
            let raw = std::fs::read_to_string(root.join(format!("shared-rust/apps/{app}.json")))
                .expect("manifest");
            let value: serde_json::Value = serde_json::from_str(&raw).expect("json");
            labels(&value, &mut |words| {
                if !en.contains_key(words) {
                    missing.push(words.to_string());
                }
            });
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "no English for {missing:#?}");
    }

    fn labels(value: &serde_json::Value, each: &mut dyn FnMut(&str)) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, value) in map {
                    match value.as_str() {
                        Some(words) if ["label", "hint", "description"].contains(&&**key) => {
                            if !words.is_empty() {
                                each(words);
                            }
                        }
                        _ => labels(value, each),
                    }
                }
            }
            serde_json::Value::Array(list) => list.iter().for_each(|value| labels(value, each)),
            _ => {}
        }
    }
}
