use crate::config::Language;
use crate::win32::system::to_wide;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::Dialogs::{
    GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};

fn png_filter_wide(lang: Language) -> Vec<u16> {
    let raw = match lang {
        Language::En => "PNG Image (*.png)\0*.png\0All Files (*.*)\0*.*\0\0",
        Language::Uk => "Зображення PNG (*.png)\0*.png\0Усі файли (*.*)\0*.*\0\0",
        Language::Zh => "PNG 图片 (*.png)\0*.png\0所有文件 (*.*)\0*.*\0\0",
    };
    raw.encode_utf16().collect()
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
        let cases = [
            (Language::En, "PNG Image (*.png)", "All Files (*.*)"),
            (Language::Uk, "Зображення PNG (*.png)", "Усі файли (*.*)"),
            (Language::Zh, "PNG 图片 (*.png)", "所有文件 (*.*)"),
        ];
        for (lang, png_label, all_label) in cases {
            let wide = png_filter_wide(lang);
            assert!(wide.len() >= 2);
            assert_eq!(&wide[wide.len() - 2..], &[0, 0]);
            let decoded = String::from_utf16(&wide).expect("valid utf-16");
            let parts: Vec<&str> = decoded.split('\0').collect();
            assert_eq!(parts[0], png_label);
            assert_eq!(parts[1], "*.png");
            assert_eq!(parts[2], all_label);
            assert_eq!(parts[3], "*.*");
            assert_eq!(parts[4], "");
            assert_eq!(parts[5], "");
        }
    }
}
