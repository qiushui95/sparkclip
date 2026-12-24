//! Turn data (never executable expressions) into static Rust tables. Only the
//! validated English schema supplies identifiers. No parsing or file I/O at runtime.
use crate::catalog::{self, Catalog, Strings};
use crate::fuzzy::normalize;
use std::fmt::Write;
use std::path::Path;

pub fn compile() {
    let bundle = catalog::load(Path::new("locales")).unwrap_or_else(|err| panic!("{err}"));
    if !bundle.missing.is_empty() {
        println!(
            "cargo:warning={} missing translations; using English. Run cargo test --test locales for details.",
            bundle.missing.len()
        );
    }
    let locales = &bundle.locales;
    let en = &locales[0];
    let mut out = String::new();
    out.push_str("pub struct Text {\n");
    for key in en.text.keys() {
        writeln!(out, "pub {key}: &'static str,").unwrap();
    }
    out.push_str("}\npub struct Counts {\n");
    for key in en.counts.keys() {
        writeln!(out, "pub {key}: Count,").unwrap();
    }
    out.push_str("}\n");

    writeln!(out, "static LOCALES: [Locale; {}] = [", locales.len()).unwrap();
    for (index, locale) in locales.iter().enumerate() {
        writeln!(
            out,
            "Locale {{ code: {:?}, name: {:?}, font: {:?},",
            locale.code, locale.name, locale.font
        )
        .unwrap();
        out.push_str("text: Text {\n");
        for (key, value) in &locale.text {
            writeln!(out, "{key}: {value:?},").unwrap();
        }
        out.push_str("}, counts: Counts {\n");
        for (key, fallback) in &en.counts {
            let (lang, forms) = match locale.counts.get(key) {
                Some(forms) => (index, forms),
                None => (0, fallback),
            };
            writeln!(
                out,
                "{key}: Count {{ lang: Language({lang}), other: {:?}, variants: &[",
                forms["other"]
            )
            .unwrap();
            for (form, template) in forms {
                if form != "other" {
                    let mut category = form.clone();
                    category[..1].make_ascii_uppercase();
                    writeln!(out, "(PluralCategory::{category}, {template:?}),").unwrap();
                }
            }
            out.push_str("] },\n");
        }
        out.push_str("}, ui: &[\n");
        for value in locale.ui.values() {
            writeln!(out, "{value:?},").unwrap();
        }
        out.push_str("] },\n");
    }
    out.push_str("];\n");

    // All tables use the same ordered keys. Missing/extra Slint setters fail to compile.
    out.push_str("fn set_strings(ui: &crate::I18n<'_>, values: &[&str]) {\n");
    for (i, key) in en.ui.keys().enumerate() {
        let setter = key.replace('-', "_");
        writeln!(out, "ui.set_{setter}(values[{i}].into());").unwrap();
    }
    out.push_str("}\n");

    write_labels(&mut out, locales, "glyphs", |c| &c.glyphs);
    write_labels(&mut out, locales, "groups", |c| &c.groups);
    let terms = search_terms(locales, "screenshot", |c| &c.text, true);
    writeln!(out, "pub const IMAGE_TERMS: &str = {terms:?};").unwrap();

    let path = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(path.join("translations.rs"), out).expect("writing translation tables");
}

fn search_terms(
    locales: &[Catalog],
    key: &str,
    section: fn(&Catalog) -> &Strings,
    aliases: bool,
) -> String {
    let mut words = String::new();
    for locale in locales {
        if !words.is_empty() {
            words.push(' ');
        }
        words.push_str(&section(locale)[key]);
        if aliases && let Some(extra) = locale.aliases.get(key) {
            words.push(' ');
            words.push_str(extra);
        }
    }
    normalize(&words)
}

fn write_labels(
    out: &mut String,
    locales: &[Catalog],
    name: &str,
    section: fn(&Catalog) -> &Strings,
) {
    writeln!(out, "pub mod {name} {{ use super::Label;").unwrap();
    for key in section(&locales[0]).keys() {
        let id = key.to_ascii_uppercase();
        let names: Vec<_> = locales.iter().map(|c| &section(c)[key]).collect();
        let search = search_terms(locales, key, section, name == "glyphs");
        writeln!(
            out,
            "pub static {id}: Label = Label {{ names: {names:?}, search: {search:?} }};"
        )
        .unwrap();
    }
    out.push_str("}\n");
}
