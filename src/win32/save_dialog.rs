use crate::i18n::Language;
use crate::win32::system::to_wide;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::Dialogs::{
    GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};

fn png_filter_wide(lang: Language) -> Vec<u16> {
    let text = lang.text();
    // Only the display names are localized; Win32 expects pairs and a final empty string.
    [
        text.png_image,
        " (*.png)\0*.png\0",
        text.png_all_files,
        " (*.*)\0*.*\0\0",
    ]
    .into_iter()
    .flat_map(str::encode_utf16)
    .collect()
}

pub fn save_png_dialog(
    owner_hwnd_raw: isize,
    src_png_path: &Path,
    lang: Language,
) -> Result<Option<PathBuf>, String> {
    if !src_png_path.exists() {
        return Err("Source PNG file missing".into());
    }

    let filter = png_filter_wide(lang);
    let def_ext = to_wide("png");

    let mut file_buf = [0u16; 1024];
    let default_name = to_wide("sparkclip-image.png");
    let copy_len = default_name.len().min(file_buf.len());
    file_buf[..copy_len].copy_from_slice(&default_name[..copy_len]);

    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: HWND(owner_hwnd_raw as *mut c_void),
        lpstrFilter: PCWSTR(filter.as_ptr()),
        nFilterIndex: 1,
        lpstrFile: PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        lpstrDefExt: PCWSTR(def_ext.as_ptr()),
        Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };

    let accepted = unsafe { GetSaveFileNameW(&mut ofn).as_bool() };
    if !accepted {
        return Ok(None);
    }

    let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
    let dest = PathBuf::from(String::from_utf16_lossy(&file_buf[..end]));
    std::fs::copy(src_png_path, &dest).map_err(|e| format!("copy failed: {e}"))?;
    Ok(Some(dest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_filter_builds_double_nul_terminated_strings_for_all_languages() {
        for lang in Language::all() {
            let text = lang.text();
            let wide = png_filter_wide(lang);
            let decoded = String::from_utf16(&wide).expect("valid utf-16");
            let parts: Vec<&str> = decoded.split('\0').collect();
            assert_eq!(parts.len(), 6);
            assert_eq!(parts[0], format!("{} (*.png)", text.png_image));
            assert_eq!(parts[1], "*.png");
            assert_eq!(parts[2], format!("{} (*.*)", text.png_all_files));
            assert_eq!(&parts[3..], &["*.*", "", ""]);
        }
    }

    #[test]
    fn png_filter_preserves_localized_labels() {
        for (code, png, all) in [
            ("en", "PNG Image", "All Files"),
            ("uk", "Зображення PNG", "Усі файли"),
            ("zh", "PNG 图片", "所有文件"),
        ] {
            let lang = Language::lookup(code).unwrap();
            let decoded = String::from_utf16(&png_filter_wide(lang)).unwrap();
            assert_eq!(decoded, format!("{png} (*.png)\0*.png\0{all} (*.*)\0*.*\0\0"));
        }
    }
}
