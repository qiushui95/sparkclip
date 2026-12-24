#[path = "../build/catalog.rs"]
mod catalog;

use std::fs;
use std::path::Path;

#[test]
fn shipped_locales_are_complete() {
    let bundle = catalog::load(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("locales")
            .as_path(),
    )
    .unwrap();
    assert!(
        bundle.missing.is_empty(),
        "English fallback used for:\n{}",
        bundle.missing.join("\n")
    );
}

const EN: &str = r#"
name = "English"
[ui]
settings = "Settings"
copy = "Copy"
[text]
failed = "Cannot save {file}: {error}"
[counts]
files = { one = "{count} file", other = "{count} files" }
[groups]
arrows = "Arrows"
[glyphs]
right_arrow = "Right arrow"
"#;

#[test]
fn one_new_file_supplies_regional_translations_and_uses_english_for_gaps() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("en.toml"), EN).unwrap();
    fs::write(
        dir.path().join("de-AT.toml"),
        r#"
        name = "Deutsch (Österreich)"
        [ui]
        settings = "Einstellungen"
        copy = " "
        [text]
        failed = "{error}: {file} konnte nicht gespeichert werden"
        [aliases]
        right_arrow = "rechts"
        "#,
    )
    .unwrap();
    let bundle = catalog::load(dir.path()).unwrap();
    let de = &bundle.locales[1];
    assert_eq!(de.code, "de-at");
    assert_eq!(de.ui["settings"], "Einstellungen");
    assert_eq!(de.ui["copy"], "Copy");
    assert_eq!(de.groups["arrows"], "Arrows");
    assert_eq!(de.glyphs["right_arrow"], "Right arrow");
    assert_eq!(de.aliases["right_arrow"], "rechts");
    assert_eq!(
        bundle.missing,
        [
            "de-at.toml: ui.copy",
            "de-at.toml: groups.arrows",
            "de-at.toml: glyphs.right_arrow",
            "de-at.toml: counts.files",
        ]
    );
}

#[test]
fn reject_mistyped_keys_placeholders_and_broken_native_labels() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("en.toml"), EN).unwrap();
    for (data, offending) in [
        ("[ui]\ncoppy = 'Kopieren'", "ui.coppy"),
        ("[text]\nfailed = 'Fehler: {error}'", "text.failed"),
        ("[text]\nfailed = '{file}: {error'", "text.failed"),
        (
            "[counts]\nfiles = { one = '{count} Datei' }",
            "counts.files",
        ),
        (
            "[counts]\nfiles = { other = '{total} Dateien' }",
            "counts.files",
        ),
        ("[aliases]\nleft_arrow = 'links'", "left_arrow"),
        ("[ui]\ncopy = \"Kopieren\\u0000X\"", "ui.copy"),
    ] {
        fs::write(
            dir.path().join("de.toml"),
            format!("name = 'Deutsch'\n{data}"),
        )
        .unwrap();
        let error = catalog::load(dir.path())
            .err()
            .expect("invalid translation accepted");
        assert!(
            error.contains("de.toml") && error.contains(offending),
            "{error}"
        );
    }
}
