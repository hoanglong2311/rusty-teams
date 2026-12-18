use std::io::{Cursor, Read as _};
use std::path::Path;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use image::codecs::png::PngEncoder;
use image::imageops::{FilterType, crop_imm, overlay, resize};
use image::{ColorType, ImageEncoder as _, ImageError, ImageReader, Limits, Rgba, RgbaImage};
use store::Store;

const META_KEY: &str = "appearance.custom_icon";
pub const MAX_FILE_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_IMAGE_DIMENSION: u32 = 4096;
const MAX_IMAGE_PIXELS: u64 = 16_777_216;
const MAX_DECODE_ALLOC_BYTES: u64 = 64 * 1024 * 1024;
const MAX_STORED_ALLOC_BYTES: u64 = 4 * 1024 * 1024;
pub const EXTENSIONS: [&str; 7] = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "ico"];
const ICON_SIZE: u32 = 512;
const TRANSPARENT_UI_MAX_SIDE: u32 = 496;
const SQUIRCLE_DOCK_SIDE: u32 = 412;
const TRANSPARENT_DOCK_SIDE: u32 = 440;
const SUPERELLIPSE_EXPONENT: f32 = 5.0;
const SQUIRCLE_SUBSAMPLES: u32 = 4;
const OPAQUE_CORNER_ALPHA: u8 = 245;
const CONTENT_ALPHA_THRESHOLD: u8 = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomAppIcon {
    squircle: bool,
    ui_png: Arc<[u8]>,
    dock_png: Arc<[u8]>,
}

impl CustomAppIcon {
    pub fn ui_png(&self) -> &[u8] {
        &self.ui_png
    }

    pub fn dock_png(&self) -> &[u8] {
        &self.dock_png
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomIconError {
    WrongType,
    TooLarge,
    Unreadable,
}

impl CustomIconError {
    pub fn locale_key(self) -> &'static str {
        match self {
            CustomIconError::WrongType => "settings.appearance.app_icon_wrong_type",
            CustomIconError::TooLarge => "settings.appearance.app_icon_too_large",
            CustomIconError::Unreadable => "settings.appearance.app_icon_unreadable",
        }
    }
}

pub fn prepare_from_path(path: &Path) -> Result<CustomAppIcon, CustomIconError> {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase);
    if !extension.is_some_and(|ext| EXTENSIONS.contains(&ext.as_str())) {
        return Err(CustomIconError::WrongType);
    }
    let metadata_size = std::fs::metadata(path)
        .map_err(|_| CustomIconError::Unreadable)?
        .len();
    if metadata_size > MAX_FILE_BYTES as u64 {
        return Err(CustomIconError::TooLarge);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| {
            file.take(MAX_FILE_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
        })
        .map_err(|_| CustomIconError::Unreadable)?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(CustomIconError::TooLarge);
    }
    prepare_from_bytes(&bytes)
}

pub fn prepare_from_bytes(raw: &[u8]) -> Result<CustomAppIcon, CustomIconError> {
    let rgba = decode_bounded(
        raw,
        MAX_IMAGE_DIMENSION,
        MAX_IMAGE_PIXELS,
        MAX_DECODE_ALLOC_BYTES,
    )?;

    let squircle = corners_opaque(&rgba);
    let ui_rgba = if squircle {
        build_squircle_ui(&rgba)
    } else {
        build_transparent_ui(&rgba).ok_or(CustomIconError::Unreadable)?
    };
    let dock_rgba = build_dock_image(&ui_rgba, squircle);
    let ui_png = encode_png(&ui_rgba)?;
    let dock_png = encode_png(&dock_rgba)?;

    Ok(CustomAppIcon {
        squircle,
        ui_png: Arc::from(ui_png),
        dock_png: Arc::from(dock_png),
    })
}

pub fn load(store: &Store) -> Option<CustomAppIcon> {
    let raw = store.meta(META_KEY).ok().flatten()?;
    if raw.trim().is_empty() {
        return None;
    }
    let (squircle, encoded) = if let Some(rest) = raw.strip_prefix("1:") {
        (true, rest)
    } else if let Some(rest) = raw.strip_prefix("0:") {
        (false, rest)
    } else {
        return None;
    };
    let ui_png = STANDARD.decode(encoded.trim()).ok()?;
    let decoded = decode_bounded(
        &ui_png,
        ICON_SIZE,
        u64::from(ICON_SIZE) * u64::from(ICON_SIZE),
        MAX_STORED_ALLOC_BYTES,
    )
    .ok()?;
    let dock_rgba = build_dock_image(&decoded, squircle);
    let dock_png = encode_png(&dock_rgba).ok()?;
    Some(CustomAppIcon {
        squircle,
        ui_png: Arc::from(ui_png),
        dock_png: Arc::from(dock_png),
    })
}

pub fn save(store: &Store, icon: &CustomAppIcon) {
    let prefix = if icon.squircle { "1:" } else { "0:" };
    let mut encoded = String::with_capacity(prefix.len() + icon.ui_png.len() * 4 / 3 + 4);
    encoded.push_str(prefix);
    STANDARD.encode_string(&icon.ui_png, &mut encoded);
    let _ = store.set_meta(META_KEY, &encoded);
}

pub fn clear(store: &Store) {
    let _ = store.set_meta(META_KEY, "");
}

fn decode_bounded(
    raw: &[u8],
    max_dim: u32,
    max_pixels: u64,
    max_alloc: u64,
) -> Result<RgbaImage, CustomIconError> {
    let probe = ImageReader::new(Cursor::new(raw))
        .with_guessed_format()
        .map_err(|_| CustomIconError::Unreadable)?;
    let (width, height) = probe
        .into_dimensions()
        .map_err(|_| CustomIconError::Unreadable)?;
    if width == 0 || height == 0 {
        return Err(CustomIconError::Unreadable);
    }
    if width > max_dim
        || height > max_dim
        || (width as u64).saturating_mul(height as u64) > max_pixels
    {
        return Err(CustomIconError::TooLarge);
    }

    let mut limits = Limits::default();
    limits.max_image_width = Some(max_dim);
    limits.max_image_height = Some(max_dim);
    limits.max_alloc = Some(max_alloc);

    let mut reader = ImageReader::new(Cursor::new(raw))
        .with_guessed_format()
        .map_err(|_| CustomIconError::Unreadable)?;
    reader.limits(limits);

    let decoded = reader.decode().map_err(|err| match err {
        ImageError::Limits(_) => CustomIconError::TooLarge,
        _ => CustomIconError::Unreadable,
    })?;
    Ok(decoded.to_rgba8())
}

fn corners_opaque(rgba: &RgbaImage) -> bool {
    let (width, height) = rgba.dimensions();
    let patch = (width.min(height) / 20).max(1);
    let x_starts = [0, width.saturating_sub(patch)];
    let y_starts = [0, height.saturating_sub(patch)];
    for x0 in x_starts {
        for y0 in y_starts {
            for y in y0..y0 + patch {
                for x in x0..x0 + patch {
                    if rgba.get_pixel(x, y)[3] < OPAQUE_CORNER_ALPHA {
                        return false;
                    }
                }
            }
        }
    }
    true
}

fn build_squircle_ui(rgba: &RgbaImage) -> RgbaImage {
    let (width, height) = rgba.dimensions();
    let side = width.min(height);
    let x0 = (width - side) / 2;
    let y0 = (height - side) / 2;
    let cropped = crop_imm(rgba, x0, y0, side, side).to_image();
    let mut square = resize(&cropped, ICON_SIZE, ICON_SIZE, FilterType::Lanczos3);
    apply_squircle_mask(&mut square);
    square
}

fn apply_squircle_mask(image: &mut RgbaImage) {
    let (width, height) = image.dimensions();
    let half_w = width as f32 / 2.0;
    let half_h = height as f32 / 2.0;
    let total_samples = (SQUIRCLE_SUBSAMPLES * SQUIRCLE_SUBSAMPLES) as f32;

    for y in 0..height {
        for x in 0..width {
            let mut inside = 0u32;
            for sy in 0..SQUIRCLE_SUBSAMPLES {
                let py = y as f32 + (sy as f32 + 0.5) / SQUIRCLE_SUBSAMPLES as f32;
                let ny = ((py - half_h) / half_h).abs().powf(SUPERELLIPSE_EXPONENT);
                for sx in 0..SQUIRCLE_SUBSAMPLES {
                    let px = x as f32 + (sx as f32 + 0.5) / SQUIRCLE_SUBSAMPLES as f32;
                    let nx = ((px - half_w) / half_w).abs().powf(SUPERELLIPSE_EXPONENT);
                    if nx + ny <= 1.0 {
                        inside += 1;
                    }
                }
            }
            if inside == 0 {
                image.get_pixel_mut(x, y)[3] = 0;
            } else if inside < SQUIRCLE_SUBSAMPLES * SQUIRCLE_SUBSAMPLES {
                let coverage = inside as f32 / total_samples;
                let alpha = &mut image.get_pixel_mut(x, y)[3];
                *alpha = (*alpha as f32 * coverage).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

fn build_transparent_ui(rgba: &RgbaImage) -> Option<RgbaImage> {
    let (width, height) = rgba.dimensions();
    let mut min_x = width;
    let mut min_y = height;
    let mut max_x = 0;
    let mut max_y = 0;
    let mut found = false;

    for y in 0..height {
        for x in 0..width {
            if rgba.get_pixel(x, y)[3] > CONTENT_ALPHA_THRESHOLD {
                found = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if !found {
        return None;
    }

    let bbox_w = max_x - min_x + 1;
    let bbox_h = max_y - min_y + 1;
    let cropped = crop_imm(rgba, min_x, min_y, bbox_w, bbox_h).to_image();
    let (scaled_w, scaled_h) = fit_dimensions(bbox_w, bbox_h, TRANSPARENT_UI_MAX_SIDE);
    let fitted = resize(&cropped, scaled_w, scaled_h, FilterType::Lanczos3);

    let mut canvas = RgbaImage::from_pixel(ICON_SIZE, ICON_SIZE, Rgba([0, 0, 0, 0]));
    let offset_x = ((ICON_SIZE - scaled_w) / 2) as i64;
    let offset_y = ((ICON_SIZE - scaled_h) / 2) as i64;
    overlay(&mut canvas, &fitted, offset_x, offset_y);
    Some(canvas)
}

fn fit_dimensions(width: u32, height: u32, max_side: u32) -> (u32, u32) {
    if width >= height {
        let scaled_h = ((height as u64 * max_side as u64 + width as u64 / 2) / width as u64)
            .max(1) as u32;
        (max_side, scaled_h)
    } else {
        let scaled_w = ((width as u64 * max_side as u64 + height as u64 / 2) / height as u64)
            .max(1) as u32;
        (scaled_w, max_side)
    }
}

fn build_dock_image(ui_rgba: &RgbaImage, squircle: bool) -> RgbaImage {
    let target_side = if squircle {
        SQUIRCLE_DOCK_SIDE
    } else {
        TRANSPARENT_DOCK_SIDE
    };
    let scaled = resize(ui_rgba, target_side, target_side, FilterType::Lanczos3);
    let mut canvas = RgbaImage::from_pixel(ICON_SIZE, ICON_SIZE, Rgba([0, 0, 0, 0]));
    let offset = ((ICON_SIZE - target_side) / 2) as i64;
    overlay(&mut canvas, &scaled, offset, offset);
    canvas
}

fn encode_png(rgba: &RgbaImage) -> Result<Vec<u8>, CustomIconError> {
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(rgba.as_raw(), rgba.width(), rgba.height(), ColorType::Rgba8.into())
        .map_err(|_| CustomIconError::Unreadable)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, ImageFormat};
    use std::io::Cursor;

    fn encode_test_image(image: RgbaImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Vec::new();
        DynamicImage::ImageRgba8(image)
            .write_to(&mut Cursor::new(&mut out), format)
            .expect("encode test image");
        out
    }

    #[test]
    fn opaque_image_is_center_cropped_squircled_and_dock_padded() {
        let raw_img = RgbaImage::from_pixel(200, 100, Rgba([20, 80, 200, 255]));
        let raw_bytes = encode_test_image(raw_img, ImageFormat::Png);

        let prepared = prepare_from_bytes(&raw_bytes).expect("prepare opaque image");
        let ui = image::load_from_memory(prepared.ui_png()).unwrap().to_rgba8();
        let dock = image::load_from_memory(prepared.dock_png()).unwrap().to_rgba8();

        assert_eq!(ui.dimensions(), (512, 512));
        assert_eq!(dock.dimensions(), (512, 512));
        assert_eq!(ui.get_pixel(0, 0)[3], 0);
        assert_eq!(ui.get_pixel(256, 256)[3], 255);
        assert_eq!(dock.get_pixel(10, 10)[3], 0);
        assert_eq!(dock.get_pixel(256, 256)[3], 255);
    }

    #[test]
    fn transparent_crest_preserves_alpha_and_aspect_ratio() {
        let mut raw_img = RgbaImage::from_pixel(160, 80, Rgba([0, 0, 0, 0]));
        for y in 20..60 {
            for x in 40..120 {
                raw_img.put_pixel(x, y, Rgba([165, 0, 68, 255]));
            }
        }
        let raw_bytes = encode_test_image(raw_img, ImageFormat::Png);

        let prepared = prepare_from_bytes(&raw_bytes).expect("prepare transparent crest");
        let ui = image::load_from_memory(prepared.ui_png()).unwrap().to_rgba8();
        let dock = image::load_from_memory(prepared.dock_png()).unwrap().to_rgba8();

        assert_eq!(ui.dimensions(), (512, 512));
        assert_eq!(dock.dimensions(), (512, 512));
        assert_eq!(ui.get_pixel(256, 40)[3], 0);
        assert_eq!(ui.get_pixel(256, 256)[3], 255);
        assert_eq!(dock.get_pixel(10, 10)[3], 0);
        assert_eq!(dock.get_pixel(256, 256)[3], 255);
    }

    #[test]
    fn store_round_trip_and_clear() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(load(&store), None);

        let raw_img = RgbaImage::from_pixel(64, 64, Rgba([220, 40, 40, 255]));
        let icon = prepare_from_bytes(&encode_test_image(raw_img, ImageFormat::Png)).unwrap();
        save(&store, &icon);
        assert_eq!(load(&store), Some(icon));

        clear(&store);
        assert_eq!(load(&store), None);
    }

    #[test]
    fn rejects_invalid_inputs_and_empty_transparent_images() {
        assert_eq!(
            prepare_from_bytes(b"not an image"),
            Err(CustomIconError::Unreadable)
        );
        let empty = RgbaImage::from_pixel(32, 32, Rgba([0, 0, 0, 0]));
        assert_eq!(
            prepare_from_bytes(&encode_test_image(empty, ImageFormat::Png)),
            Err(CustomIconError::Unreadable)
        );

        let dir = tempfile::tempdir().unwrap();
        let txt_path = dir.path().join("icon.txt");
        std::fs::write(&txt_path, b"hello").unwrap();
        assert_eq!(prepare_from_path(&txt_path), Err(CustomIconError::WrongType));
    }

    #[test]
    fn rejects_oversized_dimensions_before_full_decode() {
        let oversized = RgbaImage::from_pixel(MAX_IMAGE_DIMENSION + 1, 1, Rgba([255, 0, 0, 255]));
        let raw = encode_test_image(oversized, ImageFormat::Png);
        assert_eq!(prepare_from_bytes(&raw), Err(CustomIconError::TooLarge));
    }
}
