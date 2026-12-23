use serde::{Deserialize, Deserializer, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Uk,
    En,
    Zh,
}

impl<'de> Deserialize<'de> for Language {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Ok(Self::from_str_lossy(&raw))
    }
}

impl Language {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Uk => "uk",
            Self::En => "en",
            Self::Zh => "zh",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "uk" => Self::Uk,
            "zh" | "zh-cn" | "zh-hans" => Self::Zh,
            _ => Self::En,
        }
    }

    pub fn to_u8(self) -> u8 {
        match self {
            Self::En => 0,
            Self::Uk => 1,
            Self::Zh => 2,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Uk,
            2 => Self::Zh,
            _ => Self::En,
        }
    }

    pub fn from_locale_tag(tag: &str) -> Self {
        let lower = tag.trim().to_ascii_lowercase();
        if lower.starts_with("zh") {
            Self::Zh
        } else if lower.starts_with("uk") {
            Self::Uk
        } else {
            Self::En
        }
    }
}

pub fn detect_system_language() -> Language {
    use windows::Win32::Globalization::{
        GetUserDefaultLocaleName, GetUserDefaultUILanguage, LCIDToLocaleName,
    };

    let mut buf = [0u16; 85]; // LOCALE_NAME_MAX_LENGTH
    let len = unsafe {
        let ui_lang = GetUserDefaultUILanguage();
        let n = LCIDToLocaleName(u32::from(ui_lang), Some(&mut buf), 0);
        if n > 0 {
            n as usize
        } else {
            GetUserDefaultLocaleName(&mut buf) as usize
        }
    };
    if len == 0 {
        return Language::En;
    }
    let slice_len = len.min(buf.len());
    let end = buf[..slice_len]
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(slice_len);
    let tag = String::from_utf16_lossy(&buf[..end]);
    Language::from_locale_tag(&tag)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    System,
    Dark,
    Light,
}

impl ThemeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "dark" => Self::Dark,
            "light" => Self::Light,
            _ => Self::System,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MaterialMode {
    Mica,
    Acrylic,
    Solid,
}

impl MaterialMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mica => "mica",
            Self::Acrylic => "acrylic",
            Self::Solid => "solid",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "acrylic" => Self::Acrylic,
            "solid" => Self::Solid,
            _ => Self::Mica,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccentMode {
    Auto,
    Blue,
    Iris,
    Mint,
    Rose,
}

impl AccentMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Blue => "blue",
            Self::Iris => "iris",
            Self::Mint => "mint",
            Self::Rose => "rose",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "blue" => Self::Blue,
            "iris" => Self::Iris,
            "mint" => Self::Mint,
            "rose" => Self::Rose,
            _ => Self::Auto,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowPosition {
    Cursor,
    Caret,
    Center,
    Corner,
}

impl WindowPosition {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cursor => "cursor",
            Self::Caret => "caret",
            Self::Center => "center",
            Self::Corner => "corner",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub lang: Language,
    pub theme: ThemeMode,
    pub material: MaterialMode,
    pub accent: AccentMode,
    pub hotkey: String,
    pub emoji_hotkey: String,
    pub position: WindowPosition,
    pub startup: bool,
    pub elevated_mode: bool,
    pub dismissed_admin_tip: bool,
    pub disable_win_clipboard: bool,
    pub history_limit: usize,
    pub retention_days: u32,
    pub ignore_passwords: bool,
    pub excluded_apps: Vec<String>,
    pub recent_emoji: Vec<String>,
    pub recent_symbols: Vec<String>,
    pub check_updates: bool,
    pub skipped_version: String,
    pub last_update_check: i64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            lang: Language::En,
            theme: ThemeMode::System,
            material: MaterialMode::Mica,
            accent: AccentMode::Auto,
            hotkey: "Win+V".to_string(),
            emoji_hotkey: "Alt+Period".to_string(),
            position: WindowPosition::Cursor,
            startup: false,
            elevated_mode: false,
            dismissed_admin_tip: false,
            disable_win_clipboard: false,
            history_limit: 500,
            retention_days: 30,
            ignore_passwords: true,
            excluded_apps: vec![
                "KeePassXC.exe".to_string(),
                "1Password.exe".to_string(),
                "Bitwarden.exe".to_string(),
                "KeePass.exe".to_string(),
            ],
            recent_emoji: vec![
                "🔥", "❤️", "👍", "😂", "✨", "🙌", "🚀", "😊",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            recent_symbols: vec!["→", "—", "₴", "✓", "©", "•", "±", "∞"]
                .into_iter()
                .map(String::from)
                .collect(),
            check_updates: true,
            skipped_version: String::new(),
            last_update_check: 0,
        }
    }
}

impl Config {
    pub fn config_dir() -> PathBuf {
        if let Some(custom) = std::env::var_os("SPARKCLIP_CONFIG_DIR").filter(|v| !v.is_empty()) {
            return PathBuf::from(custom);
        }
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("SparkClip")
    }

    pub fn data_dir() -> PathBuf {
        if let Some(custom) = std::env::var_os("SPARKCLIP_DATA_DIR").filter(|v| !v.is_empty()) {
            return PathBuf::from(custom);
        }
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("SparkClip")
    }

    pub fn config_path() -> PathBuf {
        Self::config_dir().join("config.toml")
    }

    pub fn db_path() -> PathBuf {
        Self::data_dir().join("history.db")
    }

    pub fn images_dir() -> PathBuf {
        Self::data_dir().join("images")
    }

    pub fn load() -> Self {
        Self::load_from_path(&Self::config_path(), detect_system_language)
    }

    fn load_from_path<F>(path: &Path, detect_lang: F) -> Self
    where
        F: FnOnce() -> Language,
    {
        match fs::read_to_string(path) {
            Ok(raw) => toml::from_str(&raw).unwrap_or_default(),
            Err(_) => {
                let mut cfg = Self::default();
                cfg.lang = detect_lang();
                let _ = cfg.save_to_path(path);
                cfg
            }
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to_path(&Self::config_path())
    }

    fn save_to_path(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let content = toml::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(path, content)
    }

    pub fn push_recent_emoji(&mut self, glyph: &str) {
        self.recent_emoji.retain(|g| g != glyph);
        self.recent_emoji.insert(0, glyph.to_string());
        self.recent_emoji.truncate(8);
    }

    pub fn push_recent_symbol(&mut self, glyph: &str) {
        self.recent_symbols.retain(|g| g != glyph);
        self.recent_symbols.insert(0, glyph.to_string());
        self.recent_symbols.truncate(8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_roundtrip_and_lossy_parsing() {
        assert_eq!(Language::En.as_str(), "en");
        assert_eq!(Language::Uk.as_str(), "uk");
        assert_eq!(Language::Zh.as_str(), "zh");

        assert_eq!(Language::from_str_lossy("en"), Language::En);
        assert_eq!(Language::from_str_lossy("EN"), Language::En);
        assert_eq!(Language::from_str_lossy("uk"), Language::Uk);
        assert_eq!(Language::from_str_lossy("UK"), Language::Uk);
        assert_eq!(Language::from_str_lossy("zh"), Language::Zh);
        assert_eq!(Language::from_str_lossy("zh-cn"), Language::Zh);
        assert_eq!(Language::from_str_lossy("ZH-CN"), Language::Zh);
        assert_eq!(Language::from_str_lossy("zh-hans"), Language::Zh);
        assert_eq!(Language::from_str_lossy("Zh-Hans"), Language::Zh);
        assert_eq!(Language::from_str_lossy("fr"), Language::En);
        assert_eq!(Language::from_str_lossy(""), Language::En);
    }

    #[test]
    fn language_u8_roundtrip() {
        for lang in [Language::En, Language::Uk, Language::Zh] {
            assert_eq!(Language::from_u8(lang.to_u8()), lang);
        }
        assert_eq!(Language::En.to_u8(), 0);
        assert_eq!(Language::Uk.to_u8(), 1);
        assert_eq!(Language::Zh.to_u8(), 2);
        assert_eq!(Language::from_u8(99), Language::En);
    }

    #[test]
    fn language_toml_serialize_and_deserialize() {
        let mut cfg = Config::default();
        cfg.lang = Language::Zh;
        let serialized = toml::to_string_pretty(&cfg).expect("serialize config");
        assert!(serialized.contains("lang = \"zh\""));

        let parsed: Config = toml::from_str(&serialized).expect("deserialize zh");
        assert_eq!(parsed.lang, Language::Zh);

        let zh_cn: Config = toml::from_str("lang = \"zh-CN\"\nhistory_limit = 123\n")
            .expect("deserialize zh-CN");
        assert_eq!(zh_cn.lang, Language::Zh);
        assert_eq!(zh_cn.history_limit, 123);

        let zh_hans: Config =
            toml::from_str("lang = \"zh-Hans\"\n").expect("deserialize zh-Hans");
        assert_eq!(zh_hans.lang, Language::Zh);

        let unknown: Config = toml::from_str("lang = \"ja\"\nhistory_limit = 77\n")
            .expect("unknown lang should fallback safely");
        assert_eq!(unknown.lang, Language::En);
        assert_eq!(unknown.history_limit, 77);
    }

    #[test]
    fn locale_tag_mapping() {
        assert_eq!(Language::from_locale_tag("zh-CN"), Language::Zh);
        assert_eq!(Language::from_locale_tag("zh-SG"), Language::Zh);
        assert_eq!(Language::from_locale_tag("zh-Hans"), Language::Zh);
        assert_eq!(Language::from_locale_tag("zh-TW"), Language::Zh);
        assert_eq!(Language::from_locale_tag("zh-HK"), Language::Zh);
        assert_eq!(Language::from_locale_tag("zh"), Language::Zh);

        assert_eq!(Language::from_locale_tag("uk-UA"), Language::Uk);
        assert_eq!(Language::from_locale_tag("uk"), Language::Uk);

        assert_eq!(Language::from_locale_tag("en-US"), Language::En);
        assert_eq!(Language::from_locale_tag("ja-JP"), Language::En);
        assert_eq!(Language::from_locale_tag(""), Language::En);
    }

    #[test]
    fn first_launch_detects_and_persists_without_overwriting_existing() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let path = tmp.path().join("config.toml");

        // 首次启动：无配置文件，自动使用检测到的语言并落盘
        let loaded = Config::load_from_path(&path, || Language::Zh);
        assert_eq!(loaded.lang, Language::Zh);
        assert!(path.exists());
        let saved_raw = fs::read_to_string(&path).expect("read persisted config");
        assert!(saved_raw.contains("lang = \"zh\""));

        // 已有配置文件：不被系统语言检测覆盖
        fs::write(&path, "lang = \"uk\"\n").expect("write existing config");
        let existing = Config::load_from_path(&path, || Language::Zh);
        assert_eq!(existing.lang, Language::Uk);
    }

    #[test]
    fn detect_system_language_smoke() {
        let lang = detect_system_language();
        assert!(matches!(lang, Language::En | Language::Uk | Language::Zh));
    }
}
