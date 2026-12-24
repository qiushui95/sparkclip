#[path = "build/catalog.rs"]
mod catalog;
// Use precisely the clipboard search's case and punctuation folding for catalog aliases.
#[path = "src/search/fuzzy.rs"]
pub mod fuzzy;
#[path = "build/translations.rs"]
mod translations;

fn main() {
    println!("cargo:rerun-if-changed=locales");
    translations::compile();
    slint_build::compile("ui/app.slint").expect("Slint compilation failed");

    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/sparkclip.ico");
        res.set_manifest_file("assets/sparkclip.manifest");
        if let Err(err) = res.compile() {
            println!("cargo:warning=winresource skipped: {err}");
        }
    }
}
