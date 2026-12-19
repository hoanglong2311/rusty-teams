use std::collections::HashMap;
use std::io::{Cursor, Read as _};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use image::codecs::jpeg::JpegEncoder;
use image::imageops::{FilterType, fast_blur, resize};
use image::{ImageError, ImageReader, Limits, RgbImage, RgbaImage};
use serde::{Deserialize, Serialize};
use store::Store;

use crate::theme::{self, Palette, Shade};

const META_KEY: &str = "appearance.custom_themes";
const THEMES_DIR_NAME: &str = "custom-themes";
pub const EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "bmp"];
pub const MAX_FILE_BYTES: usize = 20 * 1024 * 1024;
pub const MAX_IMAGE_DIMENSION: u32 = 8192;
const MAX_IMAGE_PIXELS: u64 = 40_000_000;
const MAX_DECODE_ALLOC_BYTES: u64 = 160 * 1024 * 1024;
const WALLPAPER_MAX_WIDTH: u32 = 1920;
const WALLPAPER_MAX_HEIGHT: u32 = 1200;
const BLUR_WORK_MAX_WIDTH: u32 = 960;
const THUMB_MAX_WIDTH: u32 = 360;
const EXTRACT_SIZE: u32 = 64;
const FALLBACK_ACCENT: u32 = 0x4f78d8;
const MAX_EXTRACTED_ACCENTS: usize = 6;
const MIN_ACCENT_DISTANCE: f32 = 55.0;
pub const MAX_PRESETS: usize = 20;
pub const MAX_NAME_CHARS: usize = 32;

pub const BLUR_MIN: f32 = 0.0;
pub const BLUR_MAX: f32 = 40.0;
pub const DEFAULT_BLUR: f32 = 14.0;
pub const SURFACE_OPACITY_MIN: f32 = 0.35;
pub const SURFACE_OPACITY_MAX: f32 = 1.0;
pub const DEFAULT_SURFACE_OPACITY: f32 = 0.78;
pub const DIM_OPACITY_MIN: f32 = 0.0;
pub const DIM_OPACITY_MAX: f32 = 0.80;
pub const DEFAULT_DIM_OPACITY: f32 = 0.35;

pub const CURATED_ACCENTS: [u32; 8] = [
    0xc45a28, 0x5b5fc7, 0x2574d9, 0x1d8a68, 0xc93b6b, 0xc77d1a, 0x8249c7, 0x1a879c,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomThemeError {
    WrongType,
    TooLarge,
    Unreadable,
    TooManyPresets,
}

impl CustomThemeError {
    pub fn locale_key(self) -> &'static str {
        match self {
            CustomThemeError::WrongType => "settings.appearance.custom_theme_wrong_type",
            CustomThemeError::TooLarge => "settings.appearance.custom_theme_too_large",
            CustomThemeError::Unreadable => "settings.appearance.custom_theme_unreadable",
            CustomThemeError::TooManyPresets => "settings.appearance.custom_theme_too_many",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomThemePreset {
    pub id: String,
    pub name: String,
    pub image_file: String,
    pub extracted_accents: Vec<u32>,
    pub dominant_tint: u32,
    pub accent_hex: u32,
    pub blur_radius: f32,
    pub surface_opacity: f32,
    pub dim_opacity: f32,
}

impl CustomThemePreset {
    pub fn clamp(&mut self) {
        self.blur_radius = if self.blur_radius.is_finite() {
            self.blur_radius.clamp(BLUR_MIN, BLUR_MAX)
        } else {
            DEFAULT_BLUR
        };
        self.surface_opacity = if self.surface_opacity.is_finite() {
            self.surface_opacity
                .clamp(SURFACE_OPACITY_MIN, SURFACE_OPACITY_MAX)
        } else {
            DEFAULT_SURFACE_OPACITY
        };
        self.dim_opacity = if self.dim_opacity.is_finite() {
            self.dim_opacity.clamp(DIM_OPACITY_MIN, DIM_OPACITY_MAX)
        } else {
            DEFAULT_DIM_OPACITY
        };
        self.accent_hex &= 0xffffff;
        self.dominant_tint &= 0xffffff;
        for color in &mut self.extracted_accents {
            *color &= 0xffffff;
        }
        if self.extracted_accents.is_empty() {
            self.extracted_accents.push(self.accent_hex);
        }
    }

    pub fn auto_accent(&self) -> u32 {
        self.extracted_accents
            .first()
            .copied()
            .unwrap_or(self.accent_hex)
    }

    pub fn palettes(&self) -> (Palette, Palette) {
        generate_palettes(self.dominant_tint, self.accent_hex)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CustomThemeLibrary {
    pub active_id: Option<String>,
    pub presets: Vec<CustomThemePreset>,
}

impl CustomThemeLibrary {
    pub fn active(&self) -> Option<&CustomThemePreset> {
        let id = self.active_id.as_deref()?;
        self.presets.iter().find(|preset| preset.id == id)
    }

    pub fn active_mut(&mut self) -> Option<&mut CustomThemePreset> {
        let id = self.active_id.as_deref()?;
        self.presets.iter_mut().find(|preset| preset.id == id)
    }

    pub fn find(&self, id: &str) -> Option<&CustomThemePreset> {
        self.presets.iter().find(|preset| preset.id == id)
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut CustomThemePreset> {
        self.presets.iter_mut().find(|preset| preset.id == id)
    }

    pub fn clamp_all(&mut self) {
        for preset in &mut self.presets {
            preset.clamp();
        }
        if let Some(id) = self.active_id.as_deref()
            && !self.presets.iter().any(|preset| preset.id == id)
        {
            self.active_id = None;
        }
    }
}

pub fn themes_dir() -> Option<PathBuf> {
    store::account::process()
        .data_local_dir()
        .map(|root| root.join(THEMES_DIR_NAME))
}

pub fn load_library(store: &Store) -> CustomThemeLibrary {
    let Some(raw) = store.meta(META_KEY).ok().flatten() else {
        return CustomThemeLibrary::default();
    };
    if raw.trim().is_empty() {
        return CustomThemeLibrary::default();
    }
    let mut library: CustomThemeLibrary = serde_json::from_str(&raw).unwrap_or_default();
    library.clamp_all();
    library
}

pub fn save_library(store: &Store, library: &CustomThemeLibrary) {
    if let Ok(json) = serde_json::to_string(library) {
        let _ = store.set_meta(META_KEY, &json);
    }
}

pub fn sanitize_image_file(name: &str) -> Option<&str> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return None;
    }
    Some(name)
}

pub fn sanitize_preset_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(MAX_NAME_CHARS)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "Custom Theme".to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub fn import_preset_from_path(
    path: &Path,
) -> Result<(CustomThemePreset, Vec<u8>, Vec<u8>), CustomThemeError> {
    let dir = themes_dir().ok_or(CustomThemeError::Unreadable)?;
    import_preset_from_path_in_dir(path, &dir)
}

pub fn import_preset_from_path_in_dir(
    path: &Path,
    dir: &Path,
) -> Result<(CustomThemePreset, Vec<u8>, Vec<u8>), CustomThemeError> {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase);
    if !extension.is_some_and(|ext| EXTENSIONS.contains(&ext.as_str())) {
        return Err(CustomThemeError::WrongType);
    }
    let metadata_size = std::fs::metadata(path)
        .map_err(|_| CustomThemeError::Unreadable)?
        .len();
    if metadata_size > MAX_FILE_BYTES as u64 {
        return Err(CustomThemeError::TooLarge);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| {
            file.take(MAX_FILE_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
        })
        .map_err(|_| CustomThemeError::Unreadable)?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(CustomThemeError::TooLarge);
    }
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Custom Theme");
    import_preset_from_bytes_in_dir(&bytes, stem, dir)
}

pub fn import_preset_from_bytes_in_dir(
    raw: &[u8],
    raw_name: &str,
    dir: &Path,
) -> Result<(CustomThemePreset, Vec<u8>, Vec<u8>), CustomThemeError> {
    let rgba = decode_bounded(raw)?;
    let (dominant_tint, extracted_accents) = extract_colors(&rgba);
    let accent_hex = extracted_accents
        .first()
        .copied()
        .unwrap_or(FALLBACK_ACCENT);

    let normalized = downscale_to_fit(&rgba, WALLPAPER_MAX_WIDTH, WALLPAPER_MAX_HEIGHT);
    let source_jpeg = encode_jpeg(&normalized, 88)?;

    std::fs::create_dir_all(dir).map_err(|_| CustomThemeError::Unreadable)?;
    let id = next_preset_id();
    let image_file = format!("{id}.jpg");
    let tmp_path = dir.join(format!("{id}.jpg.tmp"));
    let final_path = dir.join(&image_file);
    std::fs::write(&tmp_path, &source_jpeg).map_err(|_| CustomThemeError::Unreadable)?;
    if std::fs::rename(&tmp_path, &final_path).is_err() {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(CustomThemeError::Unreadable);
    }

    let wallpaper_jpeg = render_blurred_jpeg(&source_jpeg, DEFAULT_BLUR)?;
    let thumb_jpeg = render_thumbnail_jpeg(&source_jpeg, DEFAULT_BLUR)?;
    let preset = CustomThemePreset {
        id,
        name: sanitize_preset_name(raw_name),
        image_file,
        extracted_accents,
        dominant_tint,
        accent_hex,
        blur_radius: DEFAULT_BLUR,
        surface_opacity: DEFAULT_SURFACE_OPACITY,
        dim_opacity: DEFAULT_DIM_OPACITY,
    };
    Ok((preset, wallpaper_jpeg, thumb_jpeg))
}

pub fn load_wallpaper_source(image_file: &str) -> Option<Vec<u8>> {
    let dir = themes_dir()?;
    load_wallpaper_source_in_dir(&dir, image_file)
}

pub fn load_wallpaper_source_in_dir(dir: &Path, image_file: &str) -> Option<Vec<u8>> {
    let safe = sanitize_image_file(image_file)?;
    std::fs::read(dir.join(safe)).ok()
}

pub fn delete_preset_file(image_file: &str) {
    if let Some(dir) = themes_dir() {
        delete_preset_file_in_dir(&dir, image_file);
    }
}

pub fn delete_preset_file_in_dir(dir: &Path, image_file: &str) {
    if let Some(safe) = sanitize_image_file(image_file) {
        let _ = std::fs::remove_file(dir.join(safe));
    }
}

pub fn render_blurred_jpeg(source_bytes: &[u8], blur_radius: f32) -> Result<Vec<u8>, CustomThemeError> {
    let sigma = blur_radius.clamp(BLUR_MIN, BLUR_MAX);
    let rgba = decode_bounded(source_bytes)?;
    let (orig_w, orig_h) = rgba.dimensions();
    if sigma <= 0.5 {
        return encode_jpeg(&rgba, 88);
    }
    let scaled_rgb = if sigma >= 6.0 && orig_w > BLUR_WORK_MAX_WIDTH {
        let new_h = ((u64::from(orig_h) * u64::from(BLUR_WORK_MAX_WIDTH)) / u64::from(orig_w))
            .max(1) as u32;
        let small = resize(&rgba, BLUR_WORK_MAX_WIDTH, new_h, FilterType::Triangle);
        let scaled_sigma = (sigma * (BLUR_WORK_MAX_WIDTH as f32 / orig_w as f32)).max(0.5);
        fast_blur(&rgba_to_rgb(&small), scaled_sigma)
    } else {
        fast_blur(&rgba_to_rgb(&rgba), sigma)
    };
    encode_rgb_jpeg(&scaled_rgb, 86)
}

pub fn render_thumbnail_jpeg(source_bytes: &[u8], blur_radius: f32) -> Result<Vec<u8>, CustomThemeError> {
    let sigma = blur_radius.clamp(BLUR_MIN, BLUR_MAX);
    let rgba = decode_bounded(source_bytes)?;
    let (orig_w, orig_h) = rgba.dimensions();
    let target_w = orig_w.min(THUMB_MAX_WIDTH).max(1);
    let target_h = ((u64::from(orig_h) * u64::from(target_w)) / u64::from(orig_w.max(1))).max(1) as u32;
    let small = resize(&rgba, target_w, target_h, FilterType::Triangle);
    let rgb = rgba_to_rgb(&small);
    let out = if sigma <= 0.5 {
        rgb
    } else {
        let scaled_sigma = (sigma * (target_w as f32 / orig_w.max(1) as f32)).max(0.5);
        fast_blur(&rgb, scaled_sigma)
    };
    encode_rgb_jpeg(&out, 82)
}

pub fn extract_colors(image: &RgbaImage) -> (u32, Vec<u32>) {
    let sample = resize(image, EXTRACT_SIZE, EXTRACT_SIZE, FilterType::Triangle);
    let mut buckets: HashMap<(u8, u8, u8), (u64, u64, u64, u64)> = HashMap::new();
    let mut mid_sum = (0u64, 0u64, 0u64, 0u64);
    let mut all_sum = (0u64, 0u64, 0u64, 0u64);

    for pixel in sample.pixels() {
        if pixel[3] < 16 {
            continue;
        }
        let (r, g, b) = (pixel[0], pixel[1], pixel[2]);
        all_sum.0 += u64::from(r);
        all_sum.1 += u64::from(g);
        all_sum.2 += u64::from(b);
        all_sum.3 += 1;
        let (_, _, l) = rgb_to_hsl(pack_rgb(r, g, b));
        if (0.12..=0.88).contains(&l) {
            mid_sum.0 += u64::from(r);
            mid_sum.1 += u64::from(g);
            mid_sum.2 += u64::from(b);
            mid_sum.3 += 1;
        }
        let key = (r >> 3, g >> 3, b >> 3);
        let entry = buckets.entry(key).or_insert((0, 0, 0, 0));
        entry.0 += u64::from(r);
        entry.1 += u64::from(g);
        entry.2 += u64::from(b);
        entry.3 += 1;
    }

    let dominant_tint = if mid_sum.3 > 0 {
        pack_rgb(
            (mid_sum.0 / mid_sum.3) as u8,
            (mid_sum.1 / mid_sum.3) as u8,
            (mid_sum.2 / mid_sum.3) as u8,
        )
    } else if all_sum.3 > 0 {
        pack_rgb(
            (all_sum.0 / all_sum.3) as u8,
            (all_sum.1 / all_sum.3) as u8,
            (all_sum.2 / all_sum.3) as u8,
        )
    } else {
        FALLBACK_ACCENT
    };

    let mut candidates: Vec<(f32, u32)> = buckets
        .into_values()
        .filter_map(|(sr, sg, sb, count)| {
            if count == 0 {
                return None;
            }
            let hex = pack_rgb((sr / count) as u8, (sg / count) as u8, (sb / count) as u8);
            let (_, sat, light) = rgb_to_hsl(hex);
            if !(0.14..=0.90).contains(&light) {
                return None;
            }
            let score = (count as f32).sqrt()
                * (0.25 + sat * 1.6)
                * (1.0 - (light - 0.52).abs() * 1.1).max(0.1);
            Some((score, hex))
        })
        .collect();
    candidates.sort_by(|left, right| right.0.total_cmp(&left.0));

    let mut accents = Vec::with_capacity(MAX_EXTRACTED_ACCENTS);
    for (_, hex) in candidates {
        if accents
            .iter()
            .all(|picked| rgb_distance(*picked, hex) >= MIN_ACCENT_DISTANCE)
        {
            accents.push(hex);
            if accents.len() >= MAX_EXTRACTED_ACCENTS {
                break;
            }
        }
    }
    if accents.is_empty() {
        accents.push(FALLBACK_ACCENT);
    }
    (dominant_tint, accents)
}

pub fn generate_palettes(dominant_tint: u32, accent_hex: u32) -> (Palette, Palette) {
    let (tint_h, tint_s, _) = rgb_to_hsl(dominant_tint & 0xffffff);
    let (acc_h, acc_s, acc_l) = rgb_to_hsl(accent_hex & 0xffffff);
    let acc_s_clamped = if acc_s < 0.08 {
        0.52
    } else {
        acc_s.clamp(0.32, 0.90)
    };
    let acc_h_eff = if acc_s < 0.08 {
        let (_, ts, _) = rgb_to_hsl(dominant_tint & 0xffffff);
        if ts >= 0.08 { tint_h } else { 220.0 }
    } else {
        acc_h
    };

    let dark = build_dark_palette(tint_h, tint_s.min(0.18), acc_h_eff, acc_s_clamped, acc_l);
    let light = build_light_palette(tint_h, tint_s.min(0.14), acc_h_eff, acc_s_clamped, acc_l);
    (dark, light)
}

fn build_dark_palette(
    tint_h: f32,
    tint_s: f32,
    acc_h: f32,
    acc_s: f32,
    acc_l: f32,
) -> Palette {
    let background = hsl_to_rgb(tint_h, tint_s, 0.08);
    let mut surface = hsl_to_rgb(tint_h, tint_s, 0.115);
    let mut reply_surface = hsl_to_rgb(tint_h, tint_s, 0.14);
    let mut row_hover = hsl_to_rgb(tint_h, tint_s, 0.16);
    let mut surface_raised = hsl_to_rgb(tint_h, tint_s, 0.185);
    let mut popup = hsl_to_rgb(tint_h, tint_s, 0.205);
    let mut popup_hover = hsl_to_rgb(tint_h, tint_s, 0.235);
    let mut popup_nested = hsl_to_rgb(tint_h, tint_s, 0.245);
    let mut popup_nested_hover = hsl_to_rgb(tint_h, tint_s, 0.275);
    ensure_strictly_above(&mut surface, background);
    ensure_strictly_above(&mut reply_surface, surface);
    ensure_strictly_above(&mut row_hover, reply_surface);
    ensure_strictly_above(&mut surface_raised, row_hover);
    ensure_strictly_above(&mut popup, surface_raised);
    ensure_strictly_above(&mut popup_hover, popup);
    ensure_strictly_above(&mut popup_nested, popup);
    ensure_strictly_above(&mut popup_nested_hover, popup_nested);

    let border = hsl_to_rgb(tint_h, tint_s, 0.22);
    let border_strong = hsl_to_rgb(tint_h, tint_s, 0.30);

    let mut accent = hsl_to_rgb(acc_h, acc_s, acc_l.clamp(0.42, 0.68));
    let on_accent = pick_on_accent(&mut accent, true);
    let bubble_own = hsl_to_rgb(acc_h, (acc_s * 0.55).min(0.45), 0.22);
    let reaction_on_own = hsl_to_rgb(acc_h, (acc_s * 0.55).min(0.45), 0.28);
    let mention_background = hsl_to_rgb(acc_h, (acc_s * 0.50).min(0.42), 0.24);
    let mention_background_own = hsl_to_rgb(acc_h, (acc_s * 0.50).min(0.42), 0.30);
    let accent_soft = hsl_to_rgb(acc_h, (acc_s * 0.85).min(0.85), 0.72);
    let accent_strong = hsl_to_rgb(acc_h, acc_s, 0.38);

    let grounds = [
        background,
        surface,
        reply_surface,
        row_hover,
        surface_raised,
        popup,
        surface_raised,
        bubble_own,
    ];
    let accent_text = lift_for_contrast(acc_h, acc_s.min(0.85), 0.68, &grounds, 3.5, true);
    let foreground = lift_hex_for_contrast(0xf2f4f8, &grounds, 4.5, true);
    let text_strong = 0xffffff;
    let text_soft = lift_hex_for_contrast(0xd6dbe4, &grounds, 4.5, true);
    let text_muted = lift_hex_for_contrast(0xadb5c4, &grounds, 3.2, true);
    let text_faint = lift_hex_for_contrast(0x8e97a8, &grounds, 2.7, true);
    let own_meta = lift_hex_for_contrast(0xbcc6d8, &[bubble_own], 3.5, true);
    let own_read = lift_for_contrast(acc_h, acc_s.min(0.80), 0.72, &[bubble_own], 3.5, true);

    Palette {
        shade: Shade::Dark,
        background,
        surface,
        surface_raised,
        row_hover,
        popup,
        popup_hover,
        popup_nested,
        popup_nested_hover,
        reply_surface,
        border,
        border_strong,
        foreground,
        text_strong,
        text_soft,
        text_muted,
        text_faint,
        accent,
        accent_text,
        accent_soft,
        accent_strong,
        on_accent,
        bubble_own,
        bubble_other: surface_raised,
        reaction_on_own,
        mention_background,
        mention_background_own,
        own_meta,
        own_read,
        drop_background: (accent << 8) | 0x26,
        selection: (accent << 8) | 0x45,
        rule_own: border_strong,
        badge_muted: text_muted,
        toast_mention: mention_background,
        ..theme::RUSTY_TEAMS.dark
    }
}

fn build_light_palette(
    tint_h: f32,
    tint_s: f32,
    acc_h: f32,
    acc_s: f32,
    acc_l: f32,
) -> Palette {
    let background = hsl_to_rgb(tint_h, tint_s, 0.91);
    let mut surface = hsl_to_rgb(tint_h, tint_s, 0.955);
    let mut reply_surface = hsl_to_rgb(tint_h, tint_s, 0.97);
    let row_hover = hsl_to_rgb(tint_h, tint_s, 0.935);
    let surface_raised = hsl_to_rgb(tint_h, tint_s, 0.93);
    let mut popup = hsl_to_rgb(tint_h, tint_s, 0.985);
    let popup_hover = hsl_to_rgb(tint_h, tint_s, 0.945);
    let popup_nested = hsl_to_rgb(tint_h, tint_s, 0.992);
    let popup_nested_hover = hsl_to_rgb(tint_h, tint_s, 0.955);
    ensure_strictly_above(&mut surface, background);
    ensure_strictly_above(&mut reply_surface, surface);
    ensure_strictly_above(&mut popup, surface);

    let border = hsl_to_rgb(tint_h, tint_s, 0.84);
    let border_strong = hsl_to_rgb(tint_h, tint_s, 0.72);

    let mut accent = hsl_to_rgb(acc_h, acc_s, acc_l.clamp(0.32, 0.56));
    let on_accent = pick_on_accent(&mut accent, false);
    let bubble_own = hsl_to_rgb(acc_h, (acc_s * 0.55).min(0.42), 0.90);
    let reaction_on_own = hsl_to_rgb(acc_h, (acc_s * 0.55).min(0.42), 0.84);
    let mention_background = hsl_to_rgb(acc_h, (acc_s * 0.50).min(0.40), 0.89);
    let mention_background_own = hsl_to_rgb(acc_h, (acc_s * 0.50).min(0.40), 0.83);
    let accent_soft = hsl_to_rgb(acc_h, acc_s, 0.48);
    let accent_strong = hsl_to_rgb(acc_h, acc_s, 0.30);

    let grounds = [
        background,
        surface,
        reply_surface,
        row_hover,
        surface_raised,
        popup,
        bubble_own,
    ];
    let accent_text = lift_for_contrast(acc_h, acc_s.min(0.88), 0.38, &grounds, 4.5, false);
    let foreground = lift_hex_for_contrast(0x1c1e24, &grounds, 4.5, false);
    let text_strong = 0x0e1015;
    let text_soft = lift_hex_for_contrast(0x2e323d, &grounds, 4.5, false);
    let text_muted = lift_hex_for_contrast(0x535969, &grounds, 3.2, false);
    let text_faint = lift_hex_for_contrast(0x676e80, &grounds, 2.7, false);
    let own_meta = lift_hex_for_contrast(0x4b5263, &[bubble_own], 3.5, false);
    let own_read = lift_for_contrast(acc_h, acc_s.min(0.88), 0.36, &[bubble_own], 3.5, false);

    Palette {
        shade: Shade::Light,
        background,
        surface,
        surface_raised,
        row_hover,
        popup,
        popup_hover,
        popup_nested,
        popup_nested_hover,
        reply_surface,
        border,
        border_strong,
        foreground,
        text_strong,
        text_soft,
        text_muted,
        text_faint,
        accent,
        accent_text,
        accent_soft,
        accent_strong,
        on_accent,
        bubble_own,
        bubble_other: reply_surface,
        reaction_on_own,
        mention_background,
        mention_background_own,
        own_meta,
        own_read,
        drop_background: (accent << 8) | 0x22,
        selection: (accent << 8) | 0x3a,
        rule_own: border_strong,
        badge_muted: text_muted,
        toast_mention: mention_background,
        ..theme::RUSTY_TEAMS.light
    }
}

fn ensure_strictly_above(value: &mut u32, floor: u32) {
    if *value <= floor {
        let r = ((floor >> 16) & 0xff).saturating_add(2);
        let g = ((floor >> 8) & 0xff).saturating_add(2);
        let b = (floor & 0xff).saturating_add(2);
        *value = pack_rgb(r as u8, g as u8, b as u8);
    }
}

fn pick_on_accent(accent: &mut u32, dark_mode: bool) -> u32 {
    let white_ratio = contrast(0xffffff, *accent);
    let dark_ratio = contrast(0x111111, *accent);
    if white_ratio >= 4.5 && white_ratio >= dark_ratio {
        return 0xffffff;
    }
    if dark_ratio >= 4.5 {
        return 0x111111;
    }
    let (h, s, mut l) = rgb_to_hsl(*accent);
    if dark_mode {
        while l < 0.90 && contrast(0x111111, *accent) < 4.5 {
            l += 0.03;
            *accent = hsl_to_rgb(h, s, l);
        }
        0x111111
    } else {
        while l > 0.14 && contrast(0xffffff, *accent) < 4.5 {
            l -= 0.03;
            *accent = hsl_to_rgb(h, s, l);
        }
        0xffffff
    }
}

fn lift_for_contrast(
    h: f32,
    s: f32,
    start_l: f32,
    grounds: &[u32],
    min_ratio: f64,
    lighter: bool,
) -> u32 {
    let mut l = start_l;
    let mut candidate = hsl_to_rgb(h, s, l);
    for _ in 0..32 {
        if grounds
            .iter()
            .all(|ground| contrast(candidate, *ground) >= min_ratio)
        {
            return candidate;
        }
        if lighter {
            l = (l + 0.025).min(0.98);
        } else {
            l = (l - 0.025).max(0.06);
        }
        candidate = hsl_to_rgb(h, s, l);
    }
    candidate
}

fn lift_hex_for_contrast(hex: u32, grounds: &[u32], min_ratio: f64, lighter: bool) -> u32 {
    let (h, s, l) = rgb_to_hsl(hex);
    lift_for_contrast(h, s, l, grounds, min_ratio, lighter)
}

fn decode_bounded(raw: &[u8]) -> Result<RgbaImage, CustomThemeError> {
    let probe = ImageReader::new(Cursor::new(raw))
        .with_guessed_format()
        .map_err(|_| CustomThemeError::Unreadable)?;
    let (width, height) = probe
        .into_dimensions()
        .map_err(|_| CustomThemeError::Unreadable)?;
    if width == 0 || height == 0 {
        return Err(CustomThemeError::Unreadable);
    }
    if width > MAX_IMAGE_DIMENSION
        || height > MAX_IMAGE_DIMENSION
        || u64::from(width).saturating_mul(u64::from(height)) > MAX_IMAGE_PIXELS
    {
        return Err(CustomThemeError::TooLarge);
    }

    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_IMAGE_DIMENSION);
    limits.max_alloc = Some(MAX_DECODE_ALLOC_BYTES);

    let mut reader = ImageReader::new(Cursor::new(raw))
        .with_guessed_format()
        .map_err(|_| CustomThemeError::Unreadable)?;
    reader.limits(limits);

    let decoded = reader.decode().map_err(|err| match err {
        ImageError::Limits(_) => CustomThemeError::TooLarge,
        _ => CustomThemeError::Unreadable,
    })?;
    Ok(decoded.to_rgba8())
}

fn downscale_to_fit(image: &RgbaImage, max_w: u32, max_h: u32) -> RgbaImage {
    let (w, h) = image.dimensions();
    if w <= max_w && h <= max_h {
        return image.clone();
    }
    let scale = (max_w as f32 / w as f32).min(max_h as f32 / h as f32);
    let new_w = ((w as f32 * scale).round() as u32).max(1);
    let new_h = ((h as f32 * scale).round() as u32).max(1);
    resize(image, new_w, new_h, FilterType::Lanczos3)
}

fn rgba_to_rgb(image: &RgbaImage) -> RgbImage {
    let (w, h) = image.dimensions();
    let mut rgb = RgbImage::new(w, h);
    for (x, y, px) in image.enumerate_pixels() {
        let alpha = u16::from(px[3]);
        let r = ((u16::from(px[0]) * alpha + 127) / 255) as u8;
        let g = ((u16::from(px[1]) * alpha + 127) / 255) as u8;
        let b = ((u16::from(px[2]) * alpha + 127) / 255) as u8;
        rgb.put_pixel(x, y, image::Rgb([r, g, b]));
    }
    rgb
}

fn encode_jpeg(image: &RgbaImage, quality: u8) -> Result<Vec<u8>, CustomThemeError> {
    encode_rgb_jpeg(&rgba_to_rgb(image), quality)
}

fn encode_rgb_jpeg(image: &RgbImage, quality: u8) -> Result<Vec<u8>, CustomThemeError> {
    let mut out = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut out, quality);
    encoder
        .encode_image(image)
        .map_err(|_| CustomThemeError::Unreadable)?;
    Ok(out)
}

fn next_preset_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("theme-{nanos:x}")
}

fn pack_rgb(r: u8, g: u8, b: u8) -> u32 {
    (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}

fn rgb_distance(a: u32, b: u32) -> f32 {
    let dr = ((a >> 16) & 0xff) as f32 - ((b >> 16) & 0xff) as f32;
    let dg = ((a >> 8) & 0xff) as f32 - ((b >> 8) & 0xff) as f32;
    let db = (a & 0xff) as f32 - (b & 0xff) as f32;
    (dr * dr + dg * dg + db * db).sqrt()
}

fn rgb_to_hsl(hex: u32) -> (f32, f32, f32) {
    let r = ((hex >> 16) & 0xff) as f32 / 255.0;
    let g = ((hex >> 8) & 0xff) as f32 / 255.0;
    let b = (hex & 0xff) as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let l = (max + min) * 0.5;
    if delta <= 1e-6 {
        return (0.0, 0.0, l);
    }
    let s = delta / (1.0 - (2.0 * l - 1.0).abs()).max(1e-6);
    let h = if (max - r).abs() <= 1e-6 {
        60.0 * (((g - b) / delta).rem_euclid(6.0))
    } else if (max - g).abs() <= 1e-6 {
        60.0 * (((b - r) / delta) + 2.0)
    } else {
        60.0 * (((r - g) / delta) + 4.0)
    };
    (h, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> u32 {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - (((h / 60.0).rem_euclid(2.0)) - 1.0).abs());
    let m = l - c * 0.5;
    let (rp, gp, bp) = match h as u32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to_u8 = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    pack_rgb(to_u8(rp), to_u8(gp), to_u8(bp))
}

fn channel_luminance(hex: u32, shift: u32) -> f64 {
    let value = f64::from((hex >> shift) & 0xff) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance(hex: u32) -> f64 {
    0.2126 * channel_luminance(hex, 16)
        + 0.7152 * channel_luminance(hex, 8)
        + 0.0722 * channel_luminance(hex, 0)
}

fn contrast(first: u32, second: u32) -> f64 {
    let (first, second) = (luminance(first), luminance(second));
    (first.max(second) + 0.05) / (first.min(second) + 0.05)
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;

    fn assert_palette_wcag(palette: &Palette, label: &str) {
        let grounds = [
            palette.background,
            palette.surface,
            palette.reply_surface,
            palette.row_hover,
            palette.surface_raised,
            palette.popup,
            palette.bubble_other,
            palette.bubble_own,
        ];
        let checks = [
            ("foreground", palette.foreground, 4.5),
            ("text_soft", palette.text_soft, 4.5),
            ("text_muted", palette.text_muted, 3.0),
            ("text_faint", palette.text_faint, 2.5),
            ("accent_text", palette.accent_text, 3.0),
        ];
        for (name, text, minimum) in checks {
            for ground in grounds {
                let ratio = contrast(text, ground);
                assert!(
                    ratio >= minimum,
                    "{label}: {name} #{text:06x} on #{ground:06x} is {ratio:.2} < {minimum}"
                );
            }
        }
        assert!(
            contrast(palette.on_accent, palette.accent) >= 4.5,
            "{label}: on_accent #{:06x} on accent #{:06x} is {:.2}",
            palette.on_accent,
            palette.accent,
            contrast(palette.on_accent, palette.accent)
        );
        assert!(
            contrast(palette.own_meta, palette.bubble_own) >= 3.0,
            "{label}: own_meta #{:06x} on bubble_own #{:06x}",
            palette.own_meta,
            palette.bubble_own
        );
    }

    #[test]
    fn generated_palettes_pass_wcag_and_layer_order_for_diverse_colors() {
        let samples = [
            0xf7e018, 0xffffff, 0x000000, 0xff2a85, 0x0a1c44, 0x10b981, 0xdc2626, 0x808080,
        ];
        for seed in samples {
            let (dark, light) = generate_palettes(seed, seed);
            let dark_layers = [
                dark.background,
                dark.surface,
                dark.reply_surface,
                dark.row_hover,
                dark.surface_raised,
                dark.popup,
                dark.popup_hover,
            ];
            assert!(
                dark_layers.windows(2).all(|pair| pair[0] < pair[1]),
                "dark layers out of order for #{seed:06x}: {dark_layers:x?}"
            );
            assert!(dark.popup_nested > dark.popup);
            assert!(dark.popup_nested_hover > dark.popup_nested);
            assert!(light.background < light.surface);
            assert!(light.surface < light.reply_surface);
            assert!(light.surface < light.popup);
            assert_palette_wcag(&dark, &format!("dark-#{seed:06x}"));
            assert_palette_wcag(&light, &format!("light-#{seed:06x}"));
        }
    }

    #[test]
    fn extract_colors_finds_distinct_swatches_and_handles_grayscale() {
        let mut multi = RgbaImage::new(64, 64);
        for (x, y, px) in multi.enumerate_pixels_mut() {
            *px = match (x < 32, y < 32) {
                (true, true) => Rgba([220, 60, 60, 255]),
                (false, true) => Rgba([40, 180, 120, 255]),
                (true, false) => Rgba([45, 110, 225, 255]),
                (false, false) => Rgba([230, 175, 45, 255]),
            };
        }
        let (_, accents) = extract_colors(&multi);
        assert!(accents.len() >= 3, "expected >=3 distinct accents, got {accents:x?}");

        let gray = RgbaImage::from_pixel(32, 32, Rgba([128, 128, 128, 255]));
        let (_, gray_accents) = extract_colors(&gray);
        assert!(!gray_accents.is_empty());
    }

    #[test]
    fn import_blur_thumbnail_and_library_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut img = RgbaImage::new(120, 80);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = Rgba([(x * 2) as u8, (y * 3) as u8, 180, 255]);
        }
        let mut png_bytes = Vec::new();
        img.write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .unwrap();
        let src_path = dir.path().join("sunset-beach.png");
        std::fs::write(&src_path, &png_bytes).unwrap();

        let (preset, wallpaper, thumb) =
            import_preset_from_path_in_dir(&src_path, dir.path()).unwrap();
        assert_eq!(preset.name, "sunset-beach");
        assert!(!wallpaper.is_empty());
        assert!(!thumb.is_empty());

        let loaded_src = load_wallpaper_source_in_dir(dir.path(), &preset.image_file).unwrap();
        assert!(!render_blurred_jpeg(&loaded_src, 0.0).unwrap().is_empty());
        assert!(!render_blurred_jpeg(&loaded_src, 20.0).unwrap().is_empty());
        assert!(!render_thumbnail_jpeg(&loaded_src, 20.0).unwrap().is_empty());

        let store = Store::open_in_memory().unwrap();
        let library = CustomThemeLibrary {
            active_id: Some(preset.id.clone()),
            presets: vec![preset.clone()],
        };
        save_library(&store, &library);
        let reloaded = load_library(&store);
        assert_eq!(reloaded, library);

        delete_preset_file_in_dir(dir.path(), &preset.image_file);
        assert!(load_wallpaper_source_in_dir(dir.path(), &preset.image_file).is_none());
    }

    #[test]
    fn sanitize_image_file_blocks_traversal() {
        assert_eq!(sanitize_image_file("theme-1.jpg"), Some("theme-1.jpg"));
        assert_eq!(sanitize_image_file("../secret.jpg"), None);
        assert_eq!(sanitize_image_file("a/b.jpg"), None);
        assert_eq!(sanitize_image_file("a\\b.jpg"), None);
        assert_eq!(sanitize_image_file(""), None);
    }
}
