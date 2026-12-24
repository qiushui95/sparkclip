//! Shared by the build script and the stricter completeness check in CI.
use icu_locale_core::LanguageIdentifier;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub type Strings = BTreeMap<String, String>;

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Catalog {
    #[serde(skip)]
    pub code: String,
    pub name: String,
    pub font: String,
    pub ui: Strings,
    pub text: Strings,
    pub counts: BTreeMap<String, Strings>,
    pub groups: Strings,
    pub glyphs: Strings,
    pub aliases: Strings,
}

pub struct Bundle {
    // English is always first, independent of filename order.
    pub locales: Vec<Catalog>,
    pub missing: Vec<String>,
}

fn valid_key(s: &str, separator: u8) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == separator)
}

fn placeholders(mut s: &str) -> Result<BTreeSet<&str>, String> {
    let mut keys = BTreeSet::new();
    while let Some((prefix, tail)) = s.split_once('{') {
        let Some((key, rest)) = tail.split_once('}') else {
            return Err("unclosed placeholder".into());
        };
        if prefix.contains('}') || !valid_key(key, b'_') {
            return Err("invalid placeholder".into());
        }
        keys.insert(key);
        s = rest;
    }
    if s.contains('}') {
        return Err("unmatched closing brace".into());
    }
    Ok(keys)
}

impl Catalog {
    fn parse(code: String, source: &str) -> Result<Self, String> {
        if code.contains('_') || code.parse::<LanguageIdentifier>().is_err() {
            return Err("expected a language tag such as uk, pt-BR or zh-Hant".into());
        }
        let mut file: Self = toml::from_str(source).map_err(|err| err.to_string())?;
        file.code = code;
        if file.name.trim().is_empty() || file.name.contains(char::is_control) {
            return Err("name must be a nonempty, single-line native language name".into());
        }
        if file.font.contains(char::is_control) {
            return Err("font must be a single Windows font family name".into());
        }
        for (section, entries) in [
            ("ui", &mut file.ui),
            ("text", &mut file.text),
            ("groups", &mut file.groups),
            ("glyphs", &mut file.glyphs),
            ("aliases", &mut file.aliases),
        ] {
            for (key, value) in entries.iter() {
                if !valid_key(key, if section == "ui" { b'-' } else { b'_' })
                    || value.contains('\0')
                {
                    return Err(format!("{section}.{key}: invalid key or embedded NUL"));
                }
                if section == "text" {
                    placeholders(value).map_err(|err| format!("text.{key}: {err}"))?;
                }
            }
            if file.code != "en" {
                entries.retain(|_, value| !value.trim().is_empty());
            } else if let Some((key, _)) = entries.iter().find(|(_, v)| v.trim().is_empty()) {
                return Err(format!("{section}.{key}: empty English fallback"));
            }
        }
        for (key, forms) in &file.counts {
            if !valid_key(key, b'_') || !forms.contains_key("other") {
                return Err(format!("counts.{key}: expected a key with an 'other' form"));
            }
            for (form, value) in forms {
                if !matches!(
                    form.as_str(),
                    "zero" | "one" | "two" | "few" | "many" | "other"
                ) || value.contains('\0')
                    || placeholders(value).ok() != Some(BTreeSet::from(["count"]))
                {
                    return Err(format!(
                        "counts.{key}.{form}: expected a CLDR form with {{count}}"
                    ));
                }
            }
        }
        Ok(file)
    }

    fn resolve(&mut self, en: &Self, missing: &mut Vec<String>) -> Result<(), String> {
        for (section, entries, base) in [
            ("ui", &mut self.ui, &en.ui),
            ("text", &mut self.text, &en.text),
            ("groups", &mut self.groups, &en.groups),
            ("glyphs", &mut self.glyphs, &en.glyphs),
        ] {
            for (key, value) in entries.iter() {
                let Some(original) = base.get(key) else {
                    return Err(format!("unknown key {section}.{key}"));
                };
                if section == "text" && placeholders(value)? != placeholders(original)? {
                    return Err(format!(
                        "text.{key}: placeholders must match English: {:?}",
                        placeholders(original)?
                    ));
                }
            }
            for (key, fallback) in base {
                if !entries.contains_key(key) {
                    missing.push(format!("{}.toml: {section}.{key}", self.code));
                    entries.insert(key.clone(), fallback.clone());
                }
            }
        }
        for key in self.counts.keys() {
            if !en.counts.contains_key(key) {
                return Err(format!("unknown key counts.{key}"));
            }
        }
        // Keep missing plural messages absent: their English text must use English rules too.
        for key in en.counts.keys() {
            if !self.counts.contains_key(key) {
                missing.push(format!("{}.toml: counts.{key}", self.code));
            }
        }
        Ok(())
    }
}

pub fn load(dir: &Path) -> Result<Bundle, String> {
    let mut by_code = BTreeMap::new();
    for entry in fs::read_dir(dir).map_err(|err| err.to_string())? {
        let path = entry.map_err(|err| err.to_string())?.path();
        if path.extension().is_none_or(|ext| ext != "toml") {
            continue;
        }
        let code = path
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .to_ascii_lowercase();
        let file = fs::read_to_string(&path).map_err(|err| format!("{}: {err}", path.display()))?;
        let catalog = Catalog::parse(code.clone(), &file)
            .map_err(|err| format!("{}: {err}", path.display()))?;
        if by_code.insert(code.clone(), catalog).is_some() {
            return Err(format!("duplicate locale: {code}"));
        }
    }
    let en = by_code.remove("en").ok_or("missing locales/en.toml")?;
    let mut missing = Vec::new();
    for locale in by_code.values_mut() {
        locale
            .resolve(&en, &mut missing)
            .map_err(|e| format!("{}.toml: {e}", locale.code))?;
    }
    let locales: Vec<_> = std::iter::once(en).chain(by_code.into_values()).collect();
    for locale in &locales {
        for key in locale.aliases.keys() {
            if key != "screenshot" && !locales[0].glyphs.contains_key(key) {
                return Err(format!("{}.toml: unknown alias target {key}", locale.code));
            }
        }
    }
    Ok(Bundle { locales, missing })
}
