//! Display-time localization following the ArtCraft convention: the English source string is the
//! lookup key, every language is one TSV catalog, and lookup happens at display time. Missing
//! entries fall back to the English source; nothing is translated at runtime.

use std::collections::HashMap;
use std::sync::OnceLock;

/// A language choice shown in the interface. Auto follows the OS locale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Auto,
    En,
    ZhHans,
    De,
    Es,
    Fr,
    Ja,
    Ko,
    Ru,
}

struct CatalogSource {
    code: &'static str,
    name: &'static str,
    cache: OnceLock<Result<HashMap<String, String>, String>>,
}

static CATALOGS: [CatalogSource; 9] = [
    CatalogSource { code: "auto", name: "Auto (system language)", cache: OnceLock::new() },
    CatalogSource { code: "en", name: "English", cache: OnceLock::new() },
    CatalogSource { code: "zh", name: "简体中文", cache: OnceLock::new() },
    CatalogSource { code: "de", name: "Deutsch", cache: OnceLock::new() },
    CatalogSource { code: "es", name: "Español", cache: OnceLock::new() },
    CatalogSource { code: "fr", name: "Français", cache: OnceLock::new() },
    CatalogSource { code: "ja", name: "日本語", cache: OnceLock::new() },
    CatalogSource { code: "ko", name: "한국어", cache: OnceLock::new() },
    CatalogSource { code: "ru", name: "Русский", cache: OnceLock::new() },
];

fn parse_catalog(source: &str) -> Result<HashMap<String, String>, String> {
    let mut entries = HashMap::new();
    for (index, line) in source.lines().enumerate() {
        let trimmed = line.trim_end_matches('\r');
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut columns = trimmed.split('\t');
        match (columns.next(), columns.next(), columns.next(), columns.next()) {
            (Some(""), Some(key), Some(value), None) if !key.is_empty() && !value.is_empty() => {
                if entries.insert(key.to_string(), value.to_string()).is_some() {
                    return Err(format!("duplicate language key on line {}", index + 1));
                }
            }
            _ => return Err(format!("invalid language catalog row {}", index + 1)),
        }
    }
    if entries.is_empty() { Err("language catalog is empty".into()) } else { Ok(entries) }
}

#[derive(Clone, Copy, Debug)]
pub enum CatalogStatus {
    Ready,
    Loading,
    Unavailable(&'static str),
}

impl CatalogSource {
    fn entries(&'static self) -> Result<&'static HashMap<String, String>, CatalogStatus> {
        if self.cache.get().is_none() {
            let result = match stkcraft_render::load_language_catalog(self.code) {
                Ok(source) => parse_catalog(&source),
                #[cfg(target_arch = "wasm32")]
                Err(stkcraft_render::ResourceError::Pending(_)) => return Err(CatalogStatus::Loading),
                Err(error) => Err(error.to_string()),
            };
            let _ = self.cache.set(result);
        }
        match self.cache.get() {
            Some(Ok(entries)) => Ok(entries),
            Some(Err(error)) => Err(CatalogStatus::Unavailable(error.as_str())),
            None => Err(CatalogStatus::Loading),
        }
    }
}

fn system_code() -> &'static str {
    let raw = std::env::var("STKCRAFT_LANG").or_else(|_| std::env::var("LANG")).or_else(|_| std::env::var("LC_ALL")).unwrap_or_default();
    let primary = raw.trim().split(['-', '_', '.', '@']).next().unwrap_or("").to_ascii_lowercase();
    match primary.as_str() {
        "zh" => "zh",
        "de" => "de",
        "es" => "es",
        "fr" => "fr",
        "ja" => "ja",
        "ko" => "ko",
        "ru" => "ru",
        _ => "en",
    }
}

impl Language {
    pub const ALL: [Self; 9] = [Self::Auto, Self::En, Self::ZhHans, Self::De, Self::Es, Self::Fr, Self::Ja, Self::Ko, Self::Ru];

    pub const fn code(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::En => "en",
            Self::ZhHans => "zh",
            Self::De => "de",
            Self::Es => "es",
            Self::Fr => "fr",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::Ru => "ru",
        }
    }

    pub fn as_str(self) -> &'static str {
        CATALOGS.iter().find(|catalog| catalog.code == self.code()).map_or("English", |catalog| catalog.name)
    }

    pub fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|language| language.code().eq_ignore_ascii_case(code.trim()))
    }

    pub fn from_env() -> Self {
        std::env::var("STKCRAFT_LANG").ok().and_then(|code| Self::parse(&code)).unwrap_or(Self::Auto)
    }

    fn resolved_code(self) -> &'static str {
        match self {
            Self::Auto => system_code(),
            other => other.code(),
        }
    }

    /// Display-time lookup. The key is the English source string; missing entries fall back to it.
    pub fn t(self, key: &'static str) -> &'static str {
        let code = self.resolved_code();
        let Some(catalog) = CATALOGS.iter().find(|catalog| catalog.code == code) else {
            return key;
        };
        catalog.entries().ok().and_then(|entries| entries.get(key)).map_or(key, String::as_str)
    }

    pub fn catalog_status(self) -> CatalogStatus {
        let code = self.resolved_code();
        CATALOGS.iter().find(|catalog| catalog.code == code).map_or(CatalogStatus::Unavailable("unknown language"), |catalog| {
            match catalog.entries() {
                Ok(_) => CatalogStatus::Ready,
                Err(status) => status,
            }
        })
    }

    pub fn catalogs() -> Vec<(&'static str, &'static str)> {
        CATALOGS.iter().map(|catalog| (catalog.code, catalog.name)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_or_duplicate_external_rows_are_rejected() {
        assert!(parse_catalog("\tPlay\tFirst\n\tPlay\tSecond\n").is_err());
        assert!(parse_catalog("\tPlay\n").is_err());
        assert!(parse_catalog("# no data\n").is_err());
    }

    #[test]
    fn catalogs_parse_and_missing_keys_fall_back_to_english() {
        assert_eq!(Language::En.t("Play"), "Play");
        assert_eq!(Language::ZhHans.t("Play"), "播放");
        assert_eq!(Language::ZhHans.t("This key is not translated"), "This key is not translated");
        assert_eq!(Language::De.t("Play"), "Abspielen");
        assert_eq!(Language::Ja.t("Play"), "再生");
        let codes: Vec<&str> = Language::catalogs().into_iter().map(|(code, _)| code).collect();
        for expected in ["auto", "en", "zh", "de", "es", "fr", "ja", "ko", "ru"] {
            assert!(codes.contains(&expected));
        }
        assert_ne!(Language::En.t("Play"), Language::ZhHans.t("Play"));
    }

    #[test]
    fn every_catalog_has_complete_non_empty_rows() {
        let en = CATALOGS.iter().find(|catalog| catalog.code == "en").expect("en catalog");
        let english = en.entries().expect("en catalog");
        assert!(!english.is_empty(), "en.tsv must not be empty");
        for key in [
            "Elements",
            "Epoch: TAI seconds since 2000-01-01T00:00:00 UTC",
            "Frame",
            "Enter a number",
            "Invalid value",
            "Element propagation unavailable until host GM is verified",
            "SPK target must be an integer",
        ] {
            assert!(english.contains_key(key), "orbital-source text missing from external catalog: {key}");
        }
        for catalog in CATALOGS.iter().filter(|catalog| catalog.code != "auto") {
            let entries = catalog.entries().expect("external catalog");
            assert_eq!(entries.len(), english.len(), "{} must have exactly the en key set", catalog.code);
            let en_keys: std::collections::HashSet<&str> = english.keys().map(String::as_str).collect();
            let catalog_keys: std::collections::HashSet<&str> = entries.keys().map(String::as_str).collect();
            assert_eq!(catalog_keys, en_keys, "{} key set differs from en", catalog.code);
            for (key, value) in entries {
                assert!(english.contains_key(key), "{} has unknown key {key}", catalog.code);
                assert!(!value.trim().is_empty(), "{} has an empty value for {key}", catalog.code);
                assert!(!value.contains('\t') && !value.contains('\n'), "{} has a malformed value for {key}", catalog.code);
                for placeholder in ["TODO", "TBD", "PLACEHOLDER", "待翻译"] {
                    assert!(!value.contains(placeholder), "{} has a placeholder for {key}", catalog.code);
                }
            }
        }
        for key in [
            "Report",
            "Import STK .sc",
            "SPICE Kernels",
            "AI Assistant",
            "Standards Library",
            "Knowledge",
            "Generate",
            "Scan",
            "Refresh",
            "Query",
            "Mount",
            "Get document",
        ] {
            assert_ne!(Language::ZhHans.t(key), key, "zh missing {key}");
            assert_ne!(Language::De.t(key), key, "de missing {key}");
        }
        assert_eq!(Language::ZhHans.t("Generate"), "生成");
        assert_eq!(Language::De.t("Generate"), "Erzeugen");
        assert_eq!(Language::Es.t("Generate"), "Generar");
        for key in ["Use SPK target", "SPK target", "Orbit type", "Argument of perigee", "True anomaly", "Edit scenario", "Exit"] {
            for language in [Language::Es, Language::Fr, Language::Ja, Language::Ko, Language::Ru] {
                assert_ne!(language.t(key), key, "{} missing {key}", language.code());
            }
        }
        assert_eq!(Language::Ja.t("Orbit type"), "軌道タイプ");
        assert!(Language::De.t("Import STK .sc").contains("STK .sc"));
        assert!(Language::Ja.t("Ctrl+K command palette").contains("Ctrl+K"));
        assert!(Language::Ko.t("HPOP: not configured").contains("HPOP"));
    }

    #[test]
    fn language_codes_round_trip() {
        for language in Language::ALL {
            assert_eq!(Language::parse(language.code()), Some(language));
        }
        assert_eq!(Language::parse("zh-Hans"), None);
        assert_eq!(Language::Auto.code(), "auto");
    }
}
