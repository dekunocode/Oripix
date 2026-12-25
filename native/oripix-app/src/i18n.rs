use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize)]
pub enum AppLanguage {
    #[default]
    Auto,
    Japanese,
    English,
    ChineseSimplified,
    ChineseTraditional,
    Thai,
    Spanish,
}

impl<'de> Deserialize<'de> for AppLanguage {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let val = serde_json::Value::deserialize(deserializer)?;
        Ok(match val {
            serde_json::Value::Number(n) => match n.as_i64() {
                Some(1) => Self::Japanese,
                Some(2) => Self::English,
                Some(3) => Self::ChineseSimplified,
                Some(4) => Self::ChineseTraditional,
                Some(5) => Self::Thai,
                Some(6) => Self::Spanish,
                _ => Self::Auto,
            },
            serde_json::Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
                "japanese" | "ja" => Self::Japanese,
                "english" | "en" => Self::English,
                "chinesesimplified" | "zh-hans" | "zh_hans" => Self::ChineseSimplified,
                "chinesetraditional" | "zh-hant" | "zh_hant" => Self::ChineseTraditional,
                "thai" | "th" => Self::Thai,
                "spanish" | "es" => Self::Spanish,
                _ => Self::Auto,
            },
            _ => Self::Auto,
        })
    }
}

impl AppLanguage {
    pub const ALL_OPTIONS: [Self; 7] = [
        Self::Auto,
        Self::Japanese,
        Self::English,
        Self::ChineseSimplified,
        Self::ChineseTraditional,
        Self::Thai,
        Self::Spanish,
    ];

    #[cfg(test)]
    pub const SUPPORTED: [Self; 6] = [
        Self::Japanese,
        Self::English,
        Self::ChineseSimplified,
        Self::ChineseTraditional,
        Self::Thai,
        Self::Spanish,
    ];

    pub fn resolve(self) -> Self {
        if self != Self::Auto {
            return self;
        }
        resolve_locale_name(&crate::win32::system_locale_name())
    }

    pub fn native_label(self, loc: &Localizer) -> String {
        match self {
            Self::Auto => loc.get("language.auto").to_string(),
            Self::Japanese => "日本語".to_string(),
            Self::English => "English".to_string(),
            Self::ChineseSimplified => "简体中文".to_string(),
            Self::ChineseTraditional => "繁體中文".to_string(),
            Self::Thai => "ไทย".to_string(),
            Self::Spanish => "Español".to_string(),
        }
    }

    pub fn font_family(self) -> &'static str {
        match self.resolve() {
            Self::Japanese => "Yu Gothic UI",
            Self::ChineseSimplified => "Microsoft YaHei UI",
            Self::ChineseTraditional => "Microsoft JhengHei UI",
            Self::Thai => "Leelawadee UI",
            _ => "Segoe UI",
        }
    }

    pub fn theme_label(self, is_dark: bool) -> &'static str {
        match (self.resolve(), is_dark) {
            (Self::Japanese, true) => "ダーク",
            (Self::Japanese, false) => "ライト",
            (Self::ChineseSimplified, true) => "深色",
            (Self::ChineseSimplified, false) => "浅色",
            (Self::ChineseTraditional, true) => "深色",
            (Self::ChineseTraditional, false) => "淺色",
            (Self::Thai, true) => "มืด",
            (Self::Thai, false) => "สว่าง",
            (Self::Spanish, true) => "Oscuro",
            (Self::Spanish, false) => "Claro",
            (_, true) => "Dark",
            (_, false) => "Light",
        }
    }

    pub fn theme_section_label(self) -> &'static str {
        match self.resolve() {
            Self::Japanese => "外観テーマ",
            Self::ChineseSimplified => "外观主题",
            Self::ChineseTraditional => "外觀主題",
            Self::Thai => "ธีม",
            Self::Spanish => "Tema",
            _ => "Theme",
        }
    }
}

pub fn resolve_locale_name(locale: &str) -> AppLanguage {
    let lower = locale.trim().to_ascii_lowercase();
    if lower.starts_with("ja") {
        return AppLanguage::Japanese;
    }
    if lower.starts_with("zh") {
        if lower.contains("hant")
            || lower.ends_with("-tw")
            || lower.ends_with("-hk")
            || lower.ends_with("-mo")
            || lower.ends_with("_tw")
            || lower.ends_with("_hk")
            || lower.ends_with("_mo")
        {
            return AppLanguage::ChineseTraditional;
        }
        return AppLanguage::ChineseSimplified;
    }
    if lower.starts_with("th") {
        return AppLanguage::Thai;
    }
    if lower.starts_with("es") {
        return AppLanguage::Spanish;
    }
    AppLanguage::English
}

const JA_JSON: &str = include_str!("../../../src/Oripix.Core/Localization/Resources/ja.json");
const EN_JSON: &str = include_str!("../../../src/Oripix.Core/Localization/Resources/en.json");
const ZH_HANS_JSON: &str =
    include_str!("../../../src/Oripix.Core/Localization/Resources/zh-Hans.json");
const ZH_HANT_JSON: &str =
    include_str!("../../../src/Oripix.Core/Localization/Resources/zh-Hant.json");
const TH_JSON: &str = include_str!("../../../src/Oripix.Core/Localization/Resources/th.json");
const ES_JSON: &str = include_str!("../../../src/Oripix.Core/Localization/Resources/es.json");

struct ResourceMaps {
    ja: HashMap<String, String>,
    en: HashMap<String, String>,
    zh_hans: HashMap<String, String>,
    zh_hant: HashMap<String, String>,
    th: HashMap<String, String>,
    es: HashMap<String, String>,
}

fn maps() -> &'static ResourceMaps {
    static MAPS: OnceLock<ResourceMaps> = OnceLock::new();
    MAPS.get_or_init(|| ResourceMaps {
        ja: serde_json::from_str(JA_JSON).expect("valid ja.json"),
        en: serde_json::from_str(EN_JSON).expect("valid en.json"),
        zh_hans: serde_json::from_str(ZH_HANS_JSON).expect("valid zh-Hans.json"),
        zh_hant: serde_json::from_str(ZH_HANT_JSON).expect("valid zh-Hant.json"),
        th: serde_json::from_str(TH_JSON).expect("valid th.json"),
        es: serde_json::from_str(ES_JSON).expect("valid es.json"),
    })
}

fn map_for(lang: AppLanguage) -> &'static HashMap<String, String> {
    let m = maps();
    match lang.resolve() {
        AppLanguage::Japanese => &m.ja,
        AppLanguage::ChineseSimplified => &m.zh_hans,
        AppLanguage::ChineseTraditional => &m.zh_hant,
        AppLanguage::Thai => &m.th,
        AppLanguage::Spanish => &m.es,
        AppLanguage::English | AppLanguage::Auto => &m.en,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Localizer {
    pub resolved: AppLanguage,
}

impl Localizer {
    pub fn new(preference: AppLanguage) -> Self {
        Self {
            resolved: preference.resolve(),
        }
    }

    pub fn get<'a>(&self, key: &'a str) -> &'a str {
        let primary = map_for(self.resolved);
        if let Some(v) = primary.get(key)
            && !v.is_empty()
        {
            return v.as_str();
        }
        if self.resolved != AppLanguage::English
            && let Some(v) = maps().en.get(key)
            && !v.is_empty()
        {
            return v.as_str();
        }
        key
    }

    /// Formats a `.NET`-style template string containing `{0}`, `{1}`, `{0:0}`, `{0:0.0}`, etc.
    pub fn fmt(&self, key: &str, args: &[&str]) -> String {
        format_template(self.get(key), args)
    }

    pub fn fmt1(&self, key: &str, a0: &str) -> String {
        self.fmt(key, &[a0])
    }

    pub fn fmt2(&self, key: &str, a0: &str, a1: &str) -> String {
        self.fmt(key, &[a0, a1])
    }

    pub fn fmt3(&self, key: &str, a0: &str, a1: &str, a2: &str) -> String {
        self.fmt(key, &[a0, a1, a2])
    }

    pub fn fmt4(&self, key: &str, a0: &str, a1: &str, a2: &str, a3: &str) -> String {
        self.fmt(key, &[a0, a1, a2, a3])
    }

    pub fn fmt5(&self, key: &str, a0: &str, a1: &str, a2: &str, a3: &str, a4: &str) -> String {
        self.fmt(key, &[a0, a1, a2, a3, a4])
    }
}

pub fn format_template(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let bytes = template.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                out.push('{');
                i += 2;
                continue;
            }
            if let Some(rel_end) = template[i + 1..].find('}') {
                let inner = &template[i + 1..i + 1 + rel_end];
                let idx_str = inner.split(':').next().unwrap_or("");
                if let Ok(idx) = idx_str.parse::<usize>()
                    && let Some(val) = args.get(idx)
                {
                    out.push_str(val);
                    i += rel_end + 2;
                    continue;
                }
            }
        } else if bytes[i] == b'}' && i + 1 < bytes.len() && bytes[i + 1] == b'}' {
            out.push('}');
            i += 2;
            continue;
        }
        let ch = template[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn all_six_languages_have_identical_non_empty_keys() {
        let en_keys: BTreeSet<&str> = map_for(AppLanguage::English)
            .keys()
            .map(String::as_str)
            .collect();
        assert!(en_keys.len() > 200, "expected rich localization dictionary");

        for lang in AppLanguage::SUPPORTED {
            let map = map_for(lang);
            let keys: BTreeSet<&str> = map.keys().map(String::as_str).collect();
            assert_eq!(
                keys, en_keys,
                "key mismatch for language {:?}: missing={:?}, extra={:?}",
                lang,
                en_keys.difference(&keys).collect::<Vec<_>>(),
                keys.difference(&en_keys).collect::<Vec<_>>()
            );
            for (k, v) in map {
                assert!(
                    !v.trim().is_empty(),
                    "empty value for key {k} in {:?}",
                    lang
                );
            }
        }
    }

    #[test]
    fn template_formatter_handles_dotnet_placeholders() {
        assert_eq!(
            format_template("合計 {0} 件 | 完了 {1} 件: {2} → {3} ({4})", &["4", "2", "10 KB", "5 KB", "-50.0%"]),
            "合計 4 件 | 完了 2 件: 10 KB → 5 KB (-50.0%)"
        );
        assert_eq!(
            format_template("ダウンロード中... ({0:0}%)", &["75"]),
            "ダウンロード中... (75%)"
        );
        assert_eq!(
            format_template("差分ピクセル: {0:0.0}% | 最大Δ: {1}", &["12.3", "24"]),
            "差分ピクセル: 12.3% | 最大Δ: 24"
        );
    }

    #[test]
    fn locale_resolution_covers_all_six_languages() {
        assert_eq!(resolve_locale_name("ja-JP"), AppLanguage::Japanese);
        assert_eq!(resolve_locale_name("en-US"), AppLanguage::English);
        assert_eq!(resolve_locale_name("zh-CN"), AppLanguage::ChineseSimplified);
        assert_eq!(resolve_locale_name("zh-Hans-SG"), AppLanguage::ChineseSimplified);
        assert_eq!(resolve_locale_name("zh-TW"), AppLanguage::ChineseTraditional);
        assert_eq!(resolve_locale_name("zh-HK"), AppLanguage::ChineseTraditional);
        assert_eq!(resolve_locale_name("zh-Hant-TW"), AppLanguage::ChineseTraditional);
        assert_eq!(resolve_locale_name("th-TH"), AppLanguage::Thai);
        assert_eq!(resolve_locale_name("es-MX"), AppLanguage::Spanish);
        assert_eq!(resolve_locale_name("fr-FR"), AppLanguage::English);
    }
}
