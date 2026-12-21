//! Desktop UI language; independent of the host and companion-board protocols.
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "system")]
    System,
    #[serde(rename = "en")]
    English,
    #[serde(rename = "zh-CN")]
    SimplifiedChinese,
    #[serde(rename = "zh-TW")]
    TraditionalChinese,
    #[serde(rename = "ja")]
    Japanese,
}

fn match_locale(tag: &str) -> Option<Language> {
    let normalized = tag.to_ascii_lowercase().replace('_', "-");
    let mut parts = normalized.split(['-', '.', '@']);
    match parts.next()? {
        "en" => Some(Language::English),
        "ja" => Some(Language::Japanese),
        "zh" => {
            let subtags: Vec<_> = parts.collect();
            Some(
                if subtags.contains(&"hant")
                    || (!subtags.contains(&"hans")
                        && subtags.iter().any(|s| matches!(*s, "tw" | "hk" | "mo")))
                {
                    Language::TraditionalChinese
                } else {
                    Language::SimplifiedChinese
                },
            )
        }
        _ => None,
    }
}

pub fn system_language() -> Language {
    static SYSTEM_LANGUAGE: OnceLock<Language> = OnceLock::new();
    *SYSTEM_LANGUAGE.get_or_init(|| {
        sys_locale::get_locales()
            .find_map(|tag| match_locale(&tag))
            .unwrap_or(Language::English)
    })
}

impl Language {
    pub fn resolved(self) -> Self {
        if self == Self::System {
            system_language()
        } else {
            self
        }
    }

    /// Same catalog as the webviews. Only call for application-owned text.
    pub fn text(self, key: &str) -> &str {
        static EN: OnceLock<serde_json::Value> = OnceLock::new();
        static TW: OnceLock<serde_json::Value> = OnceLock::new();
        static JA: OnceLock<serde_json::Value> = OnceLock::new();
        let catalog = match self.resolved() {
            Self::English => EN.get_or_init(|| {
                serde_json::from_str(include_str!("../../src/lib/locales/en.json"))
                    .expect("English catalog")
            }),
            Self::TraditionalChinese => TW.get_or_init(|| {
                serde_json::from_str(include_str!("../../src/lib/locales/zh-TW.json"))
                    .expect("Traditional Chinese catalog")
            }),
            Self::Japanese => JA.get_or_init(|| {
                serde_json::from_str(include_str!("../../src/lib/locales/ja.json"))
                    .expect("Japanese catalog")
            }),
            _ => return key,
        };
        catalog
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or(key)
    }
}

// A newer or invalid saved preference must not reset unrelated settings.
pub fn deserialize_saved_language<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Language, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_preferred_languages_with_script_precedence() {
        for (input, expected) in [
            ("en-US", Language::English),
            ("ja-JP", Language::Japanese),
            ("zh-Hant", Language::TraditionalChinese),
            ("zh_HK", Language::TraditionalChinese),
            ("zh-MO", Language::TraditionalChinese),
            ("zh-TW", Language::TraditionalChinese),
            ("zh-Hans-HK", Language::SimplifiedChinese),
            ("zh-CN", Language::SimplifiedChinese),
            ("zh-SG", Language::SimplifiedChinese),
            ("zh", Language::SimplifiedChinese),
        ] {
            assert_eq!(match_locale(input), Some(expected), "{input}");
        }
        assert_eq!(match_locale("fr-FR"), None);
    }
}
