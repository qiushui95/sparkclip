use image::{DynamicImage, ImageBuffer, Rgba, RgbaImage};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct SavedImage {
    pub content_hash: String,
    pub full_path: PathBuf,
    pub thumb_path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub byte_size: u64,
}

/// Decode a Windows CF_DIB or CF_DIBV5 memory block into an RGBA image.
pub fn dib_to_rgba(dib: &[u8]) -> Option<RgbaImage> {
    if dib.len() < 40 {
        return None;
    }
    let header_size = u32::from_le_bytes(dib[0..4].try_into().ok()?) as usize;
    if header_size < 40 || dib.len() < header_size {
        return None;
    }
    let width = i32::from_le_bytes(dib[4..8].try_into().ok()?);
    let height_raw = i32::from_le_bytes(dib[8..12].try_into().ok()?);
    let bpp = u16::from_le_bytes(dib[14..16].try_into().ok()?);
    let compression = u32::from_le_bytes(dib[16..20].try_into().ok()?);
    let colors_used = u32::from_le_bytes(dib[32..36].try_into().ok()?) as usize;

    if width <= 0 || height_raw == 0 || width > 16384 || height_raw.unsigned_abs() > 16384 {
        return None;
    }
    let w = width as u32;
    let h = height_raw.unsigned_abs();
    let top_down = height_raw < 0;

    // BI_RGB = 0, BI_BITFIELDS = 3
    if compression != 0 && compression != 3 {
        return None;
    }
    if bpp != 32 && bpp != 24 {
        return None;
    }

    let mut pixel_offset = header_size;
    // For BITMAPINFOHEADER (40 bytes) with BI_BITFIELDS, 3 DWORD color masks follow header
    if header_size == 40 && compression == 3 {
        pixel_offset += 12;
    } else if colors_used > 0 && bpp <= 8 {
        pixel_offset += colors_used * 4;
    }

    let row_bytes = (w as usize * bpp as usize).div_ceil(32) * 4;
    let needed = pixel_offset.checked_add(row_bytes.checked_mul(h as usize)?)?;
    if dib.len() < needed {
        return None;
    }

    let pixels = &dib[pixel_offset..];
    let mut img: RgbaImage = ImageBuffer::new(w, h);
    let mut any_non_zero_alpha = false;

    for y in 0..h {
        let src_y = if top_down { y } else { h - 1 - y } as usize;
        let row = &pixels[src_y * row_bytes..(src_y + 1) * row_bytes];
        for x in 0..w {
            let xi = x as usize;
            let (r, g, b, a) = if bpp == 32 {
                let b = row[xi * 4];
                let g = row[xi * 4 + 1];
                let r = row[xi * 4 + 2];
                let a = row[xi * 4 + 3];
                if a != 0 {
                    any_non_zero_alpha = true;
                }
                (r, g, b, a)
            } else {
                let b = row[xi * 3];
                let g = row[xi * 3 + 1];
                let r = row[xi * 3 + 2];
                (r, g, b, 255)
            };
            img.put_pixel(x, y, Rgba([r, g, b, a]));
        }
    }

    // Many Windows apps (like Snipping Tool / GDI screenshots) write 32bpp DIBs with alpha=0 everywhere.
    if bpp == 32 && !any_non_zero_alpha {
        for px in img.pixels_mut() {
            px.0[3] = 255;
        }
    }

    Some(img)
}

/// Encode an RGBA image to Windows 32-bit bottom-up CF_DIB bytes for clipboard pasting.
pub fn rgba_to_dib(img: &RgbaImage) -> Vec<u8> {
    let w = img.width();
    let h = img.height();
    let row_bytes = (w as usize) * 4;
    let image_size = row_bytes * (h as usize);
    let mut out = vec![0u8; 40 + image_size];

    // BITMAPINFOHEADER (40 bytes)
    out[0..4].copy_from_slice(&40u32.to_le_bytes()); // biSize
    out[4..8].copy_from_slice(&(w as i32).to_le_bytes()); // biWidth
    out[8..12].copy_from_slice(&(h as i32).to_le_bytes()); // biHeight (positive = bottom-up)
    out[12..14].copy_from_slice(&1u16.to_le_bytes()); // biPlanes
    out[14..16].copy_from_slice(&32u16.to_le_bytes()); // biBitCount
    out[16..20].copy_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    out[20..24].copy_from_slice(&(image_size as u32).to_le_bytes()); // biSizeImage

    let raw = img.as_raw();
    if row_bytes > 0 {
        for (src_row, dst_row) in raw
            .chunks_exact(row_bytes)
            .rev()
            .zip(out[40..].chunks_exact_mut(row_bytes))
        {
            for (src, dst) in src_row
                .as_chunks::<4>()
                .0
                .iter()
                .zip(dst_row.as_chunks_mut::<4>().0.iter_mut())
            {
                dst[0] = src[2]; // B
                dst[1] = src[1]; // G
                dst[2] = src[0]; // R
                dst[3] = src[3]; // A
            }
        }
    }
    out
}

pub fn compute_image_hash(img: &RgbaImage) -> String {
    let mut hasher = Sha256::new();
    hasher.update(img.width().to_le_bytes());
    hasher.update(img.height().to_le_bytes());
    hasher.update(img.as_raw());
    format!("img_{:x}", hasher.finalize())
}

pub fn image_paths_for_hash(images_dir: &Path, hash_hex: &str) -> (PathBuf, PathBuf) {
    (
        images_dir.join(format!("{hash_hex}.png")),
        images_dir.join(format!("{hash_hex}_thumb.png")),
    )
}

pub fn save_rgba_image_with_hash(
    img: &RgbaImage,
    images_dir: &Path,
    hash_hex: String,
) -> std::io::Result<SavedImage> {
    fs::create_dir_all(images_dir)?;
    let (full_path, thumb_path) = image_paths_for_hash(images_dir, &hash_hex);

    if !full_path.exists() {
        img.save(&full_path).map_err(std::io::Error::other)?;
    }

    if !thumb_path.exists() {
        let dyn_img = DynamicImage::ImageRgba8(img.clone());
        let thumb = dyn_img.thumbnail(200, 120);
        thumb.save(&thumb_path).map_err(std::io::Error::other)?;
    }

    let byte_size = fs::metadata(&full_path).map(|m| m.len()).unwrap_or(0);

    Ok(SavedImage {
        content_hash: hash_hex,
        full_path,
        thumb_path,
        width: img.width(),
        height: img.height(),
        byte_size,
    })
}

#[cfg(test)]
pub fn save_rgba_image(img: &RgbaImage, images_dir: &Path) -> std::io::Result<SavedImage> {
    let hash_hex = compute_image_hash(img);
    save_rgba_image_with_hash(img, images_dir, hash_hex)
}

pub fn load_png_as_dib(path: &Path) -> Option<Vec<u8>> {
    let dyn_img = image::open(path).ok()?;
    let rgba = dyn_img.to_rgba8();
    Some(rgba_to_dib(&rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_dib_rgba() {
        let mut img = RgbaImage::new(4, 3);
        img.put_pixel(0, 0, Rgba([255, 10, 20, 255]));
        img.put_pixel(3, 2, Rgba([5, 128, 240, 255]));

        let dib = rgba_to_dib(&img);
        let decoded = dib_to_rgba(&dib).expect("decode dib");
        assert_eq!(decoded.dimensions(), (4, 3));
        assert_eq!(decoded.get_pixel(0, 0).0, [255, 10, 20, 255]);
        assert_eq!(decoded.get_pixel(3, 2).0, [5, 128, 240, 255]);
    }
}
