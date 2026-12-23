use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// When true, `Config::load_checked()` encountered a corrupted, empty, or unexpectedly missing
/// `config.toml` alongside an existing database. In safe mode, implicit `Config::save()` calls
/// (e.g. recent emoji, theme, update timestamps) never overwrite `config.toml` with defaults.
static CONFIG_SAFE_MODE: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Uk,
    En,
}

impl Language {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Uk => "uk",
            Self::En => "en",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "en" => Self::En,
            _ => Self::Uk,
        }
    }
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
    pub replace_win_emoji: bool,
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
            replace_win_emoji: true,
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

    pub fn crash_log_path() -> PathBuf {
        Self::data_dir().join("crash.log")
    }
}

pub struct ConfigLoadResult {
    pub config: Config,
    pub corrupted: bool,
}

impl Config {
    pub fn load_checked_from(path: &std::path::Path, existing_db_path: Option<&std::path::Path>) -> ConfigLoadResult {
        match fs::read_to_string(path) {
            Ok(raw) => {
                if raw.trim().is_empty() {
                    let backup = path.with_extension("toml.corrupt");
                    let _ = fs::copy(path, &backup);
                    return ConfigLoadResult {
                        config: Self::default(),
                        corrupted: true,
                    };
                }
                match toml::from_str::<Config>(&raw) {
                    Ok(cfg) => ConfigLoadResult {
                        config: cfg,
                        corrupted: false,
                    },
                    Err(_) => {
                        let backup = path.with_extension("toml.corrupt");
                        let _ = fs::copy(path, &backup);
                        ConfigLoadResult {
                            config: Self::default(),
                            corrupted: true,
                        }
                    }
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                // If history.db already exists, a missing config.toml is unexpected -> enter safe mode
                if existing_db_path.is_some_and(|db| db.exists()) {
                    return ConfigLoadResult {
                        config: Self::default(),
                        corrupted: true,
                    };
                }
                let cfg = Self::default();
                let _ = cfg.save_to(path);
                ConfigLoadResult {
                    config: cfg,
                    corrupted: false,
                }
            }
            Err(_) => ConfigLoadResult {
                config: Self::default(),
                corrupted: true,
            },
        }
    }

    pub fn load_checked() -> ConfigLoadResult {
        let res = Self::load_checked_from(&Self::config_path(), Some(&Self::db_path()));
        CONFIG_SAFE_MODE.store(res.corrupted, Ordering::SeqCst);
        res
    }

    pub fn is_safe_mode() -> bool {
        CONFIG_SAFE_MODE.load(Ordering::SeqCst)
    }

    pub fn load() -> Self {
        Self::load_checked().config
    }

    /// Writes configuration strictly atomically via temp file + sync + rename.
    /// Never falls back to in-place truncation, so an interrupted write preserves the prior file.
    pub fn save_to(&self, target: &std::path::Path) -> std::io::Result<()> {
        let dir = target.parent().unwrap_or_else(|| std::path::Path::new("."));
        fs::create_dir_all(dir)?;
        let content = toml::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = dir.join(format!("config.toml.tmp.{}", std::process::id()));
        {
            use std::io::Write;
            let mut f = fs::File::create(&tmp)?;
            f.write_all(content.as_bytes())?;
            f.sync_all()?;
        }
        if let Err(e) = fs::rename(&tmp, target) {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        Ok(())
    }

    /// Saves config atomically unless running in corrupted-config safe mode (prevents implicit
    /// saves like recent emoji or update checks from overwriting a damaged config with defaults).
    pub fn save(&self) -> std::io::Result<()> {
        if CONFIG_SAFE_MODE.load(Ordering::SeqCst) {
            return Ok(());
        }
        self.save_to(&Self::config_path())
    }

    /// Explicitly persists user-confirmed settings and exits safe mode ONLY if the atomic write succeeds.
    pub fn save_explicit(&self) -> std::io::Result<()> {
        self.save_to(&Self::config_path())?;
        CONFIG_SAFE_MODE.store(false, Ordering::SeqCst);
        Ok(())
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
    fn load_checked_detects_corrupt_empty_and_missing_with_db_and_save_is_atomic() {
        let dir = tempfile::tempdir().unwrap();
        let cfg_path = dir.path().join("config.toml");
        let fake_db = dir.path().join("history.db");

        // 1. Corrupted TOML -> flagged corrupted, backup created, original intact
        fs::write(&cfg_path, "history_limit = \"not_a_number\"\n").unwrap();
        let res = Config::load_checked_from(&cfg_path, None);
        assert!(res.corrupted);
        assert!(cfg_path.with_extension("toml.corrupt").exists());

        // 2. Empty 0-byte config -> flagged corrupted (does NOT silently accept serde defaults)
        fs::write(&cfg_path, "   \n").unwrap();
        let res_empty = Config::load_checked_from(&cfg_path, None);
        assert!(res_empty.corrupted);

        // 3. Missing config when history.db already exists -> flagged corrupted (safe mode)
        let _ = fs::remove_file(&cfg_path);
        fs::write(&fake_db, b"sqlite").unwrap();
        let res_missing = Config::load_checked_from(&cfg_path, Some(&fake_db));
        assert!(res_missing.corrupted);
        assert!(!cfg_path.exists(), "Must not overwrite missing config when DB already exists");

        // 4. Atomic save_to + load_checked_from round-trip
        let cfg = Config {
            history_limit: 250,
            retention_days: 90,
            ..Config::default()
        };
        cfg.save_to(&cfg_path).unwrap();
        let loaded = Config::load_checked_from(&cfg_path, Some(&fake_db));
        assert!(!loaded.corrupted);
        assert_eq!(loaded.config.history_limit, 250);
        assert_eq!(loaded.config.retention_days, 90);
    }
}
