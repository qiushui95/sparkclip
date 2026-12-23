use image::imageops::FilterType;
use image::{ImageFormat, Rgba};
use std::io::Cursor;
use std::path::Path;
use windows::Graphics::Imaging::{BitmapDecoder, SoftwareBitmap};
use windows::Media::Ocr::{OcrEngine, OcrResult};
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

pub fn recognize_image_file(png_path: &Path) -> Result<String, String> {
    let bytes = preprocess_for_ocr(png_path)?;

    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let did_init = hr.is_ok();
        let res = recognize_bytes_inner(&bytes);
        if did_init {
            CoUninitialize();
        }
        res
    }
}

/// Automatically normalizes dark-mode screenshots (inverts to dark text on white)
/// and upscales smaller UI screenshots 2x so Windows OCR reads crisp glyphs.
pub fn preprocess_for_ocr(png_path: &Path) -> Result<Vec<u8>, String> {
    let dyn_img = image::open(png_path).map_err(|e| format!("open image: {e}"))?;
    let mut rgba = dyn_img.to_rgba8();

    let pixel_count = (rgba.width() as u64) * (rgba.height() as u64);
    if pixel_count > 0 {
        let mut lum_sum: f64 = 0.0;
        let step = ((pixel_count / 4096).max(1)) as usize;
        let mut sampled = 0u64;
        for px in rgba.pixels().step_by(step) {
            let [r, g, b, _] = px.0;
            lum_sum += 0.299 * (r as f64) + 0.587 * (g as f64) + 0.114 * (b as f64);
            sampled += 1;
        }
        let mean_lum = if sampled > 0 {
            lum_sum / (sampled as f64)
        } else {
            255.0
        };

        if mean_lum < 128.0 {
            for px in rgba.pixels_mut() {
                let [r, g, b, _] = px.0;
                *px = Rgba([255 - r, 255 - g, 255 - b, 255]);
            }
        }
    }

    let max_dim = OcrEngine::MaxImageDimension().unwrap_or(2600).clamp(1000, 4096);
    if rgba.width() > max_dim || rgba.height() > max_dim {
        let scale = (max_dim as f64 / rgba.width() as f64)
            .min(max_dim as f64 / rgba.height() as f64);
        let nw = ((rgba.width() as f64 * scale).round() as u32).max(1);
        let nh = ((rgba.height() as f64 * scale).round() as u32).max(1);
        rgba = image::imageops::resize(&rgba, nw, nh, FilterType::Triangle);
    } else if rgba.width() < 1200 && rgba.height() < 1200 {
        let cap = max_dim.min(2400);
        let nw = (rgba.width() * 2).min(cap);
        let nh = (rgba.height() * 2).min(cap);
        rgba = image::imageops::resize(&rgba, nw, nh, FilterType::CatmullRom);
    }

    let mut out = Cursor::new(Vec::new());
    rgba.write_to(&mut out, ImageFormat::Png)
        .map_err(|e| format!("encode png: {e}"))?;
    Ok(out.into_inner())
}

fn extract_result_text(result: &OcrResult) -> String {
    let mut lines_out = Vec::new();
    if let Ok(lines) = result.Lines() {
        let count = lines.Size().unwrap_or(0);
        for i in 0..count {
            if let Ok(line) = lines.GetAt(i)
                && let Ok(txt) = line.Text() {
                    let s = txt.to_string();
                    if !s.trim().is_empty() {
                        lines_out.push(s);
                    }
                }
        }
    }

    let joined = if !lines_out.is_empty() {
        lines_out.join("\n")
    } else {
        result
            .Text()
            .map(|h| h.to_string())
            .unwrap_or_default()
    };
    joined.trim().to_string()
}

fn is_cyrillic(c: char) -> bool {
    matches!(c as u32, 0x0400..=0x052F)
}

fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic()
        || matches!(c as u32, 0x00C0..=0x024F)
}

/// Scores OCR output to distinguish real words from cross-script hallucinations
/// (e.g. "Xoqy BiHAOBC 6YB cTapa LUTYKY" vs real Cyrillic/Latin prose).
pub fn score_ocr_readability(text: &str) -> i64 {
    if text.trim().is_empty() {
        return i64::MIN / 2;
    }
    let mut score: i64 = 0;

    for raw in text.split_whitespace() {
        let token = raw.trim_matches(|c: char| {
            matches!(
                c,
                ',' | '.' | ';' | ':' | '!' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '"'
                    | '\'' | '«' | '»' | '—' | '-' | '…' | '`' | '’'
            )
        });
        if token.is_empty() {
            continue;
        }

        let chars: Vec<char> = token.chars().collect();
        let has_digit = chars.iter().any(|c| c.is_ascii_digit());
        let has_cyr = chars.iter().any(|&c| is_cyrillic(c));
        let has_lat = chars.iter().any(|&c| is_latin(c));
        let has_junk = chars.iter().any(|&c| {
            matches!(c, '•' | 'æ' | 'Æ' | '~' | '|' | '^' | '\\' | '_')
        });

        if has_junk {
            score -= 30;
        }

        if chars.len() >= 2 && (has_cyr || has_lat) {
            if has_digit {
                score -= 35;
                continue;
            }
            if has_cyr && has_lat {
                score -= 30;
                continue;
            }
            let pure_letters = chars.iter().all(|c| c.is_alphabetic());
            if !pure_letters {
                score -= 20;
                continue;
            }

            // Detect mixed internal case like "BiHAOBC" or "cTapa" or "yrOUHhTM"
            let mut internal_weird_case = false;
            for w in chars.windows(2) {
                if w[0].is_lowercase() && w[1].is_uppercase() {
                    internal_weird_case = true;
                    break;
                }
            }
            if internal_weird_case {
                score -= 28;
            } else {
                score += (chars.len() as i64) * 12;
            }
        }
    }

    score
}

fn recognize_best_language(bitmap: &SoftwareBitmap) -> Result<String, String> {
    let mut engines: Vec<OcrEngine> = Vec::new();
    let mut seen_scripts: Vec<String> = Vec::new();

    if let Ok(langs) = OcrEngine::AvailableRecognizerLanguages() {
        let count = langs.Size().unwrap_or(0);
        // Priority 1: Ukrainian if installed; Priority 2: any Cyrillic + English/Latin
        let mut all_langs = Vec::new();
        for i in 0..count {
            if let Ok(l) = langs.GetAt(i) {
                let tag = l.LanguageTag().map(|h| h.to_string()).unwrap_or_default();
                all_langs.push((tag, l));
            }
        }

        // Prefer uk first if present
        all_langs.sort_by_key(|(tag, _)| {
            let lower = tag.to_ascii_lowercase();
            if lower.starts_with("uk") {
                0
            } else if lower.starts_with("en") {
                1
            } else {
                2
            }
        });

        for (tag, lang) in all_langs {
            let bucket = tag
                .split('-')
                .next()
                .unwrap_or(&tag)
                .to_ascii_lowercase();
            if !seen_scripts.contains(&bucket)
                && let Ok(eng) = OcrEngine::TryCreateFromLanguage(&lang) {
                    seen_scripts.push(bucket);
                    engines.push(eng);
                    if engines.len() >= 3 {
                        break;
                    }
                }
        }
    }

    if engines.is_empty()
        && let Ok(eng) = OcrEngine::TryCreateFromUserProfileLanguages() {
            engines.push(eng);
        }

    if engines.is_empty() {
        return Err("no_language_pack".to_string());
    }

    let mut best: Option<(i64, String)> = None;
    let mut succeeded_any = false;
    for eng in engines {
        if let Ok(op) = eng.RecognizeAsync(bitmap)
            && let Ok(res) = op.join()
        {
            succeeded_any = true;
            let text = extract_result_text(&res);
            if !text.is_empty() {
                let s = score_ocr_readability(&text);
                if best.as_ref().is_none_or(|(prev_s, _)| s > *prev_s) {
                    best = Some((s, text));
                }
            }
        }
    }

    if let Some((_, t)) = best {
        Ok(t)
    } else if succeeded_any {
        Err("no_text".to_string())
    } else {
        Err("ocr_failed".to_string())
    }
}

fn recognize_bytes_inner(bytes: &[u8]) -> Result<String, String> {
    let stream = InMemoryRandomAccessStream::new().map_err(|e| format!("stream: {e}"))?;
    let writer = DataWriter::CreateDataWriter(&stream).map_err(|e| format!("writer: {e}"))?;
    writer
        .WriteBytes(bytes)
        .map_err(|e| format!("write bytes: {e}"))?;
    writer
        .StoreAsync()
        .map_err(|e| format!("store async: {e}"))?
        .join()
        .map_err(|e| format!("store join: {e}"))?;
    writer
        .FlushAsync()
        .map_err(|e| format!("flush async: {e}"))?
        .join()
        .map_err(|e| format!("flush join: {e}"))?;
    let _ = writer.DetachStream();

    stream.Seek(0).map_err(|e| format!("seek: {e}"))?;

    let decoder = BitmapDecoder::CreateAsync(&stream)
        .map_err(|e| format!("decoder create: {e}"))?
        .join()
        .map_err(|e| format!("decoder join: {e}"))?;
    let bitmap = decoder
        .GetSoftwareBitmapAsync()
        .map_err(|e| format!("bitmap async: {e}"))?
        .join()
        .map_err(|e| format!("bitmap join: {e}"))?;

    recognize_best_language(&bitmap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, DeleteDC, DeleteObject,
        GetDIBits, SelectObject, SetBkColor, SetTextColor, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS, FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, FONT_QUALITY,
        SRCCOPY,
    };

    #[test]
    fn prefers_readable_script_over_garble() {
        let garble = "Xoqy yrOUHhTM, 40M)' nicng nepe3æamaxeHH9 BiHAOBC B MeHe 6YB cTapa LUTYKY";
        let cyrillic = "Хочу уточнити чому після перезавантаження Віндовс в мене був стара штука";
        assert!(score_ocr_readability(cyrillic) > score_ocr_readability(garble));
    }

    #[test]
    fn recognizes_dark_mode_cyrillic_without_latin_garble() {
        let has_cyrillic_pack = OcrEngine::AvailableRecognizerLanguages()
            .ok()
            .map(|langs| {
                let n = langs.Size().unwrap_or(0);
                (0..n).any(|i| {
                    langs
                        .GetAt(i)
                        .ok()
                        .and_then(|l| l.LanguageTag().ok())
                        .map(|t| {
                            let low = t.to_string().to_ascii_lowercase();
                            low.starts_with("uk") || low.starts_with("ru")
                        })
                        .unwrap_or(false)
                })
            })
            .unwrap_or(false);
        if !has_cyrillic_pack {
            return;
        }

        let w = 680i32;
        let h = 110i32;
        let dir = tempfile::tempdir().unwrap();
        let png_path = dir.path().join("dark_cyr.png");

        let mut rgba = RgbaImage::from_pixel(w as u32, h as u32, Rgba([32, 35, 43, 255]));
        unsafe {
            let hdc = CreateCompatibleDC(None);
            let hbmp = CreateCompatibleBitmap(hdc, w, h);
            let old_bmp = SelectObject(hdc, hbmp.into());

            let dark_bg = windows::Win32::Graphics::Gdi::CreateSolidBrush(
                windows::Win32::Foundation::COLORREF(0x002B2320),
            );
            let rect = windows::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            };
            windows::Win32::Graphics::Gdi::FillRect(hdc, &rect, dark_bg);
            let _ = DeleteObject(dark_bg.into());

            let font_name: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
            let hfont = CreateFontW(
                28,
                0,
                0,
                0,
                500,
                0,
                0,
                0,
                FONT_CHARSET(0),
                FONT_OUTPUT_PRECISION(0),
                FONT_CLIP_PRECISION(0),
                FONT_QUALITY(4),
                0,
                windows::core::PCWSTR(font_name.as_ptr()),
            );
            let old_font = SelectObject(hdc, hfont.into());
            SetBkColor(hdc, windows::Win32::Foundation::COLORREF(0x002B2320));
            SetTextColor(hdc, windows::Win32::Foundation::COLORREF(0x00FBF6F4));

            let txt: Vec<u16> = "Хочу уточнити чому стара система".encode_utf16().collect();
            let _ = windows::Win32::Graphics::Gdi::TextOutW(hdc, 24, 38, &txt);
            let _ = BitBlt(hdc, 0, 0, w, h, Some(hdc), 0, 0, SRCCOPY);

            let mut bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut raw = vec![0u8; (w * h * 4) as usize];
            GetDIBits(
                hdc,
                hbmp,
                0,
                h as u32,
                Some(raw.as_mut_ptr() as *mut _),
                &mut bi,
                DIB_RGB_COLORS,
            );
            for y in 0..h as u32 {
                for x in 0..w as u32 {
                    let i = ((y * w as u32 + x) * 4) as usize;
                    rgba.put_pixel(x, y, Rgba([raw[i + 2], raw[i + 1], raw[i], 255]));
                }
            }
            SelectObject(hdc, old_font);
            SelectObject(hdc, old_bmp);
            let _ = DeleteObject(hfont.into());
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(hdc);
        }

        rgba.save(&png_path).unwrap();
        let recognized = recognize_image_file(&png_path).expect("Dark Cyrillic OCR should succeed");
        let cyr_count = recognized.chars().filter(|&c| is_cyrillic(c)).count();
        assert!(
            cyr_count >= 12,
            "Expected Cyrillic characters instead of Latin garble, got: {recognized:?}"
        );
    }

    #[test]
    fn recognizes_rendered_png_text_offline() {
        // Render clean dark-on-white text onto a 520x120 GDI DIB and save as PNG
        let w = 520i32;
        let h = 120i32;
        let dir = tempfile::tempdir().unwrap();
        let png_path = dir.path().join("ocr_sample.png");

        let mut rgba = RgbaImage::from_pixel(w as u32, h as u32, Rgba([255, 255, 255, 255]));
        unsafe {
            let hdc = CreateCompatibleDC(None);
            let hbmp = CreateCompatibleBitmap(hdc, w, h);
            let old_bmp = SelectObject(hdc, hbmp.into());

            // Fill white
            let white = windows::Win32::Graphics::Gdi::CreateSolidBrush(
                windows::Win32::Foundation::COLORREF(0x00FFFFFF),
            );
            let rect = windows::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            };
            windows::Win32::Graphics::Gdi::FillRect(hdc, &rect, white);
            let _ = DeleteObject(white.into());

            let font_name: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
            let hfont = CreateFontW(
                36,
                0,
                0,
                0,
                600,
                0,
                0,
                0,
                FONT_CHARSET(0),
                FONT_OUTPUT_PRECISION(0),
                FONT_CLIP_PRECISION(0),
                FONT_QUALITY(4),
                0,
                windows::core::PCWSTR(font_name.as_ptr()),
            );
            let old_font = SelectObject(hdc, hfont.into());
            SetBkColor(hdc, windows::Win32::Foundation::COLORREF(0x00FFFFFF));
            SetTextColor(hdc, windows::Win32::Foundation::COLORREF(0x00000000));

            let txt: Vec<u16> = "SparkClip Rust OCR 2026".encode_utf16().collect();
            let _ = windows::Win32::Graphics::Gdi::TextOutW(hdc, 24, 38, &txt);

            let _ = BitBlt(hdc, 0, 0, w, h, Some(hdc), 0, 0, SRCCOPY);

            let mut bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut raw = vec![0u8; (w * h * 4) as usize];
            GetDIBits(
                hdc,
                hbmp,
                0,
                h as u32,
                Some(raw.as_mut_ptr() as *mut _),
                &mut bi,
                DIB_RGB_COLORS,
            );

            for y in 0..h as u32 {
                for x in 0..w as u32 {
                    let i = ((y * w as u32 + x) * 4) as usize;
                    rgba.put_pixel(x, y, Rgba([raw[i + 2], raw[i + 1], raw[i], 255]));
                }
            }

            SelectObject(hdc, old_font);
            SelectObject(hdc, old_bmp);
            let _ = DeleteObject(hfont.into());
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(hdc);
        }

        rgba.save(&png_path).unwrap();
        let recognized = recognize_image_file(&png_path).expect("Windows OCR should recognize text");
        let lower = recognized.to_ascii_lowercase();
        assert!(
            lower.contains("sparkclip") && lower.contains("ocr") && lower.contains("2026"),
            "Unexpected OCR result: {recognized:?}"
        );
    }
}
