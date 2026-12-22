use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use app_base::custom_icon::{self, CustomAppIcon};
use app_ui_kit::custom_theme::{self, CustomThemeLibrary, CustomThemePreset};
use gpui_kit::*;
use store::Store;

use crate::appearance::{self, AppearanceSettings, ChatLayout, FontChoice, SystemTheme, ThemeChoice};
use crate::theme::{self, ColorScheme};
use crate::zoom;

#[derive(Clone, Default)]
pub struct ActiveAppearance {
    settings: AppearanceSettings,
    system: SystemTheme,
    custom_icon: Option<CustomAppIcon>,
    custom_icon_image: Option<Arc<Image>>,
    icon_revision: u64,
    custom_themes: CustomThemeLibrary,
    active_wallpaper: Option<Arc<Image>>,
    wallpaper_dim: f32,
    preset_thumbnails: HashMap<String, Arc<Image>>,
    blur_generation: u64,
}

impl Global for ActiveAppearance {}

pub fn system_theme(appearance: WindowAppearance) -> SystemTheme {
    SystemTheme {
        dark: matches!(
            appearance,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
        high_contrast: appearance::system_high_contrast(),
    }
}

/// How long to wait after a theme file changed before it is read.
const THEME_FILE_SETTLE: Duration = Duration::from_millis(150);

pub fn install(store: &Store, cx: &mut App) {
    // Before the settings load: the saved scheme may be a custom one.
    theme::custom::apply_sources(theme::custom::read_sources());
    let settings = appearance::load(store);
    let system = system_theme(cx.window_appearance());
    let custom_icon = custom_icon::load(store);
    let custom_icon_image = custom_icon
        .as_ref()
        .map(|icon| Arc::new(Image::from_bytes(ImageFormat::Png, icon.ui_png().to_vec())));
    let custom_themes = custom_theme::load_library(store);
    let mut preset_thumbnails = HashMap::new();
    let mut active_wallpaper = None;
    let mut wallpaper_dim = 0.0;

    for preset in &custom_themes.presets {
        if let Some(src) = custom_theme::load_wallpaper_source(&preset.image_file) {
            if let Ok(thumb) = custom_theme::render_thumbnail_jpeg(&src, preset.blur_radius) {
                preset_thumbnails.insert(
                    preset.id.clone(),
                    Arc::new(Image::from_bytes(ImageFormat::Jpeg, thumb)),
                );
            }
            if custom_themes.active_id.as_deref() == Some(preset.id.as_str()) {
                if let Ok(wallpaper) = custom_theme::render_blurred_jpeg(&src, preset.blur_radius) {
                    active_wallpaper = Some(Arc::new(Image::from_bytes(ImageFormat::Jpeg, wallpaper)));
                }
                wallpaper_dim = preset.dim_opacity;
            }
        }
    }

    theme::activate_scheme(settings.color_scheme);
    theme::set_active_shade(settings.theme.shade(system));
    apply_font_choice(settings.font, cx);
    if let Some(active_preset) = custom_themes.active() {
        theme::set_custom_palettes(Some(active_preset.palettes()));
        theme::set_surface_opacity(active_preset.surface_opacity);
        wallpaper_dim = active_preset.dim_opacity;
    } else {
        theme::set_custom_palettes(None);
        theme::set_surface_opacity(1.0);
    }
    zoom::set_factor(settings.zoom);
    cx.set_global(ActiveAppearance {
        settings,
        system,
        custom_icon,
        custom_icon_image,
        icon_revision: 0,
        custom_themes,
        active_wallpaper,
        wallpaper_dim,
        preset_thumbnails,
        blur_generation: 0,
    });
}

/// Point the theme at the desktop fonts or back at the bundled one. The caller runs
/// `theme::apply` afterwards when the UI is already up.
fn apply_font_choice(choice: FontChoice, cx: &App) {
    let fonts = match choice {
        FontChoice::Teams => None,
        FontChoice::System => Some(app_ui_kit::system_font::detect()),
    };
    theme::use_system_fonts(fonts, cx);
}

pub fn current(cx: &App) -> AppearanceSettings {
    cx.try_global::<ActiveAppearance>()
        .map(|active| active.settings)
        .unwrap_or_default()
}

pub fn has_custom_icon(cx: &App) -> bool {
    cx.try_global::<ActiveAppearance>()
        .is_some_and(|active| active.custom_icon.is_some())
}

pub fn icon_revision(cx: &App) -> u64 {
    cx.try_global::<ActiveAppearance>()
        .map_or(0, |active| active.icon_revision)
}

pub fn app_icon_png(cx: &App) -> Cow<'static, [u8]> {
    if let Some(bytes) = cx
        .try_global::<ActiveAppearance>()
        .and_then(|active| active.custom_icon.as_ref().map(|icon| icon.ui_png().to_vec()))
    {
        Cow::Owned(bytes)
    } else {
        Cow::Borrowed(current(cx).app_icon.png())
    }
}

pub fn app_icon_image(cx: &App) -> Arc<Image> {
    if let Some(image) = cx
        .try_global::<ActiveAppearance>()
        .and_then(|active| active.custom_icon_image.clone())
    {
        return image;
    }
    crate::views::title_bar::app_icon_image(current(cx).app_icon)
}

pub fn custom_themes(cx: &App) -> CustomThemeLibrary {
    cx.try_global::<ActiveAppearance>()
        .map(|active| active.custom_themes.clone())
        .unwrap_or_default()
}

pub fn active_custom_theme(cx: &App) -> Option<CustomThemePreset> {
    cx.try_global::<ActiveAppearance>()
        .and_then(|active| active.custom_themes.active().cloned())
}

pub fn wallpaper(cx: &App) -> Option<(Arc<Image>, f32)> {
    let active = cx.try_global::<ActiveAppearance>()?;
    if active.custom_themes.active_id.is_none() || theme::shade() == theme::Shade::HighContrast {
        return None;
    }
    Some((active.active_wallpaper.clone()?, active.wallpaper_dim))
}

pub fn preset_thumbnail(id: &str, cx: &App) -> Option<Arc<Image>> {
    cx.try_global::<ActiveAppearance>()
        .and_then(|active| active.preset_thumbnails.get(id).cloned())
}

/// The shade the user picked, before a scheme locked to one shade has its say.
pub fn chosen_shade(cx: &App) -> crate::theme::Shade {
    current(cx).theme.shade(system(cx))
}

fn system(cx: &App) -> SystemTheme {
    cx.try_global::<ActiveAppearance>()
        .map(|active| active.system)
        .unwrap_or_default()
}

fn update_active(cx: &mut App, f: impl FnOnce(&mut ActiveAppearance)) {
    let mut state = cx
        .try_global::<ActiveAppearance>()
        .cloned()
        .unwrap_or_default();
    f(&mut state);
    cx.set_global(state);
}

fn store_settings(settings: AppearanceSettings, store: &Store, cx: &mut App) {
    appearance::save(store, &settings);
    store_settings_in_memory(settings, cx);
}

fn store_settings_in_memory(settings: AppearanceSettings, cx: &mut App) {
    update_active(cx, |active| {
        active.settings = settings;
    });
}

fn deactivate_custom_theme_state(active: &mut ActiveAppearance, store: &Store) {
    if active.custom_themes.active_id.is_some() {
        active.custom_themes.active_id = None;
        custom_theme::save_library(store, &active.custom_themes);
    }
    active.active_wallpaper = None;
    active.wallpaper_dim = 0.0;
    active.blur_generation = active.blur_generation.wrapping_add(1);
    theme::set_custom_palettes(None);
    theme::set_surface_opacity(1.0);
}

fn restyle(cx: &mut App) {
    let active = cx.global::<ActiveAppearance>();
    let shade = active.settings.theme.shade(active.system);
    theme::activate_scheme(active.settings.color_scheme);
    theme::set_active_shade(shade);
    theme::apply(cx);
    cx.refresh_windows();
}

/// Takes the custom themes just read. When they differ from the installed ones, the chosen
/// scheme is looked up again, so a changed theme restyles the app at once. A scheme whose file
/// is gone for a moment (an editor may replace a file) stays as it was, and the saved choice is
/// untouched.
fn apply_theme_files(sources: Vec<theme::custom::ThemeSource>, cx: &mut App) {
    if !theme::custom::apply_sources(sources) || cx.try_global::<ActiveAppearance>().is_none() {
        return;
    }
    let settings = current(cx);
    let pending = settings.pending_scheme.and_then(theme::scheme_by_id);
    let settings = AppearanceSettings {
        color_scheme: pending
            .or_else(|| theme::scheme_by_id(settings.color_scheme.id))
            .unwrap_or(settings.color_scheme),
        pending_scheme: settings.pending_scheme.filter(|_| pending.is_none()),
        ..settings
    };
    store_settings_in_memory(settings, cx);
    restyle(cx);
}

/// Follows the theme files for as long as the app runs, so saving one restyles Rusty Teams
/// without a restart.
pub fn watch_theme_files(cx: &mut App) {
    cx.spawn(async move |cx| {
        let mut watcher = theme::watch::ThemeWatcher::new();
        loop {
            watcher.retarget(theme::custom::watch_targets());
            let sources = cx
                .background_spawn(async { theme::custom::read_sources() })
                .await;
            cx.update(|cx| apply_theme_files(sources, cx));
            if !watcher.changed().await {
                break;
            }
            // A save is several file events; read once the burst has passed.
            cx.background_executor().timer(THEME_FILE_SETTLE).await;
            watcher.settle();
        }
    })
    .detach();
}

pub fn set_color_scheme(scheme: &'static ColorScheme, store: &Store, cx: &mut App) {
    let settings = AppearanceSettings {
        color_scheme: scheme,
        pending_scheme: None,
        ..current(cx)
    };
    appearance::save(store, &settings);
    update_active(cx, |active| {
        active.settings = settings;
        deactivate_custom_theme_state(active, store);
    });
    theme::set_active_scheme(scheme.id);
    theme::set_active_shade(settings.theme.shade(system(cx)));
    theme::apply(cx);
    cx.refresh_windows();
}

pub fn clear_active_custom_theme(store: &Store, cx: &mut App) {
    let settings = current(cx);
    update_active(cx, |active| {
        deactivate_custom_theme_state(active, store);
    });
    theme::set_active_scheme(settings.color_scheme.id);
    theme::set_active_shade(settings.theme.shade(system(cx)));
    theme::apply(cx);
    cx.refresh_windows();
}

pub fn add_and_activate_custom_theme(
    preset: CustomThemePreset,
    wallpaper_jpeg: Vec<u8>,
    thumb_jpeg: Vec<u8>,
    store: &Store,
    cx: &mut App,
) -> Result<(), custom_theme::CustomThemeError> {
    let current_len = cx
        .try_global::<ActiveAppearance>()
        .map_or(0, |active| active.custom_themes.presets.len());
    if current_len >= custom_theme::MAX_PRESETS {
        custom_theme::delete_preset_file(&preset.image_file);
        return Err(custom_theme::CustomThemeError::TooManyPresets);
    }

    let wallpaper_img = Arc::new(Image::from_bytes(ImageFormat::Jpeg, wallpaper_jpeg));
    let thumb_img = Arc::new(Image::from_bytes(ImageFormat::Jpeg, thumb_jpeg));
    let palettes = preset.palettes();
    let opacity = preset.surface_opacity;
    let dim = preset.dim_opacity;
    let preset_id = preset.id.clone();

    update_active(cx, |active| {
        active.preset_thumbnails.insert(preset_id.clone(), thumb_img);
        active.custom_themes.active_id = Some(preset_id);
        active.custom_themes.presets.push(preset);
        active.active_wallpaper = Some(wallpaper_img);
        active.wallpaper_dim = dim;
        active.blur_generation = active.blur_generation.wrapping_add(1);
        custom_theme::save_library(store, &active.custom_themes);
    });
    theme::set_custom_palettes(Some(palettes));
    theme::set_surface_opacity(opacity);
    theme::apply(cx);
    cx.refresh_windows();
    Ok(())
}

pub fn activate_custom_theme(id: &str, store: &Store, cx: &mut App) {
    let Some(preset) = cx
        .try_global::<ActiveAppearance>()
        .and_then(|active| active.custom_themes.find(id).cloned())
    else {
        return;
    };
    let generation = {
        let mut next_gen = 1u64;
        update_active(cx, |active| {
            active.custom_themes.active_id = Some(preset.id.clone());
            active.wallpaper_dim = preset.dim_opacity;
            active.blur_generation = active.blur_generation.wrapping_add(1);
            next_gen = active.blur_generation;
            custom_theme::save_library(store, &active.custom_themes);
        });
        next_gen
    };
    theme::set_custom_palettes(Some(preset.palettes()));
    theme::set_surface_opacity(preset.surface_opacity);
    theme::apply(cx);
    cx.refresh_windows();

    let preset_id = preset.id.clone();
    let image_file = preset.image_file.clone();
    let blur = preset.blur_radius;
    cx.spawn(async move |cx| {
        let rendered = cx
            .background_executor()
            .spawn(async move {
                let src = custom_theme::load_wallpaper_source(&image_file)?;
                let wallpaper = custom_theme::render_blurred_jpeg(&src, blur).ok()?;
                let thumb = custom_theme::render_thumbnail_jpeg(&src, blur).ok()?;
                Some((wallpaper, thumb))
            })
            .await;
        let Some((wallpaper, thumb)) = rendered else {
            return;
        };
        let _ = cx.update(|cx| {
            let matches = cx.try_global::<ActiveAppearance>().is_some_and(|active| {
                active.blur_generation == generation
                    && active.custom_themes.active_id.as_deref() == Some(preset_id.as_str())
            });
            if !matches {
                return;
            }
            update_active(cx, |active| {
                active.active_wallpaper =
                    Some(Arc::new(Image::from_bytes(ImageFormat::Jpeg, wallpaper)));
                active
                    .preset_thumbnails
                    .insert(preset_id, Arc::new(Image::from_bytes(ImageFormat::Jpeg, thumb)));
            });
            cx.refresh_windows();
        });
    })
    .detach();
}

pub fn preview_custom_theme_opacity(surface_opacity: f32, dim_opacity: f32, cx: &mut App) {
    let opacity = surface_opacity.clamp(
        custom_theme::SURFACE_OPACITY_MIN,
        custom_theme::SURFACE_OPACITY_MAX,
    );
    let dim = dim_opacity.clamp(custom_theme::DIM_OPACITY_MIN, custom_theme::DIM_OPACITY_MAX);
    update_active(cx, |active| {
        active.wallpaper_dim = dim;
        if let Some(preset) = active.custom_themes.active_mut() {
            preset.surface_opacity = opacity;
            preset.dim_opacity = dim;
        }
    });
    theme::set_surface_opacity(opacity);
    cx.refresh_windows();
}

pub fn commit_custom_theme_tuning(store: &Store, cx: &App) {
    if let Some(active) = cx.try_global::<ActiveAppearance>() {
        custom_theme::save_library(store, &active.custom_themes);
    }
}

pub fn set_custom_theme_accent(accent_hex: u32, store: &Store, cx: &mut App) {
    let mut updated_palettes = None;
    update_active(cx, |active| {
        if let Some(preset) = active.custom_themes.active_mut() {
            preset.accent_hex = accent_hex & 0xffffff;
            updated_palettes = Some(preset.palettes());
            custom_theme::save_library(store, &active.custom_themes);
        }
    });
    if let Some(palettes) = updated_palettes {
        theme::set_custom_palettes(Some(palettes));
        theme::apply(cx);
        cx.refresh_windows();
    }
}

pub fn set_custom_theme_blur(blur_radius: f32, store: &Store, cx: &mut App) {
    let blur = blur_radius.clamp(custom_theme::BLUR_MIN, custom_theme::BLUR_MAX);
    let mut target = None;
    update_active(cx, |active| {
        active.blur_generation = active.blur_generation.wrapping_add(1);
        let generation = active.blur_generation;
        if let Some(preset) = active.custom_themes.active_mut() {
            preset.blur_radius = blur;
            target = Some((generation, preset.id.clone(), preset.image_file.clone()));
            custom_theme::save_library(store, &active.custom_themes);
        }
    });
    let Some((generation, preset_id, image_file)) = target else {
        return;
    };
    cx.spawn(async move |cx| {
        let rendered = cx
            .background_executor()
            .spawn(async move {
                let src = custom_theme::load_wallpaper_source(&image_file)?;
                let wallpaper = custom_theme::render_blurred_jpeg(&src, blur).ok()?;
                let thumb = custom_theme::render_thumbnail_jpeg(&src, blur).ok()?;
                Some((wallpaper, thumb))
            })
            .await;
        let Some((wallpaper, thumb)) = rendered else {
            return;
        };
        let _ = cx.update(|cx| {
            let matches = cx.try_global::<ActiveAppearance>().is_some_and(|active| {
                active.blur_generation == generation
                    && active.custom_themes.active_id.as_deref() == Some(preset_id.as_str())
            });
            if !matches {
                return;
            }
            update_active(cx, |active| {
                active.active_wallpaper =
                    Some(Arc::new(Image::from_bytes(ImageFormat::Jpeg, wallpaper)));
                active
                    .preset_thumbnails
                    .insert(preset_id, Arc::new(Image::from_bytes(ImageFormat::Jpeg, thumb)));
            });
            cx.refresh_windows();
        });
    })
    .detach();
}

pub fn reset_custom_theme_tuning(store: &Store, cx: &mut App) {
    let mut auto_accent = None;
    update_active(cx, |active| {
        if let Some(preset) = active.custom_themes.active_mut() {
            let accent = preset.auto_accent();
            preset.accent_hex = accent;
            preset.surface_opacity = custom_theme::DEFAULT_SURFACE_OPACITY;
            preset.dim_opacity = custom_theme::DEFAULT_DIM_OPACITY;
            active.wallpaper_dim = custom_theme::DEFAULT_DIM_OPACITY;
            auto_accent = Some((accent, preset.palettes()));
        }
    });
    if let Some((_, palettes)) = auto_accent {
        theme::set_custom_palettes(Some(palettes));
        theme::set_surface_opacity(custom_theme::DEFAULT_SURFACE_OPACITY);
        theme::apply(cx);
        cx.refresh_windows();
    }
    set_custom_theme_blur(custom_theme::DEFAULT_BLUR, store, cx);
}

pub fn rename_custom_theme(id: &str, new_name: &str, store: &Store, cx: &mut App) {
    let cleaned = custom_theme::sanitize_preset_name(new_name);
    let mut changed = false;
    update_active(cx, |active| {
        if let Some(preset) = active.custom_themes.find_mut(id)
            && preset.name != cleaned
        {
            preset.name = cleaned;
            custom_theme::save_library(store, &active.custom_themes);
            changed = true;
        }
    });
    if changed {
        cx.refresh_windows();
    }
}

pub fn delete_custom_theme(id: &str, store: &Store, cx: &mut App) {
    let mut removed_file = None;
    let mut was_active = false;
    update_active(cx, |active| {
        if let Some(pos) = active.custom_themes.presets.iter().position(|p| p.id == id) {
            let removed = active.custom_themes.presets.remove(pos);
            removed_file = Some(removed.image_file);
            active.preset_thumbnails.remove(id);
            if active.custom_themes.active_id.as_deref() == Some(id) {
                was_active = true;
                active.custom_themes.active_id = None;
                active.active_wallpaper = None;
                active.wallpaper_dim = 0.0;
                active.blur_generation = active.blur_generation.wrapping_add(1);
            }
            custom_theme::save_library(store, &active.custom_themes);
        }
    });
    if let Some(ref file) = removed_file {
        custom_theme::delete_preset_file(file);
    }
    if was_active {
        let settings = current(cx);
        theme::set_custom_palettes(None);
        theme::set_surface_opacity(1.0);
        theme::set_active_scheme(settings.color_scheme.id);
        theme::set_active_shade(settings.theme.shade(system(cx)));
        theme::apply(cx);
        cx.refresh_windows();
    } else if removed_file.is_some() {
        cx.refresh_windows();
    }
}

pub fn set_font(choice: FontChoice, store: &Store, cx: &mut App) {
    let settings = AppearanceSettings {
        font: choice,
        ..current(cx)
    };
    store_settings(settings, store, cx);
    apply_font_choice(choice, cx);
    theme::apply(cx);
    cx.refresh_windows();
}

pub fn set_theme(choice: ThemeChoice, store: &Store, cx: &mut App) {
    let settings = AppearanceSettings {
        theme: choice,
        ..current(cx)
    };
    store_settings(settings, store, cx);
    restyle(cx);
}

#[allow(dead_code)]
pub fn set_chat_layout(chat_layout: ChatLayout, store: &Store, cx: &mut App) {
    let settings = AppearanceSettings {
        chat_layout,
        ..current(cx)
    };
    store_settings(settings, store, cx);
    restyle(cx);
}

pub fn is_frost_navy_xmas(cx: &App) -> bool {
    let active = current(cx);
    active_custom_theme(cx).is_none()
        && active.color_scheme.id == theme::FROST_NAVY.id
        && active.chat_layout == ChatLayout::Slack
}

pub fn toggle_frost_navy_xmas(store: &Store, cx: &mut App) {
    let settings = if is_frost_navy_xmas(cx) {
        AppearanceSettings {
            color_scheme: &theme::RUSTY_TEAMS,
            theme: ThemeChoice::Dark,
            chat_layout: ChatLayout::Teams,
            ..current(cx)
        }
    } else {
        AppearanceSettings {
            color_scheme: &theme::FROST_NAVY,
            theme: ThemeChoice::Dark,
            chat_layout: ChatLayout::Slack,
            ..current(cx)
        }
    };
    appearance::save(store, &settings);
    update_active(cx, |active| {
        active.settings = settings;
        deactivate_custom_theme_state(active, store);
    });
    theme::set_active_scheme(settings.color_scheme.id);
    theme::set_active_shade(settings.theme.shade(system(cx)));
    theme::apply(cx);
    cx.refresh_windows();
}

pub fn set_custom_icon(icon: CustomAppIcon, store: &Store, cx: &mut App) {
    custom_icon::save(store, &icon);
    let image = Arc::new(Image::from_bytes(ImageFormat::Png, icon.ui_png().to_vec()));
    update_active(cx, |active| {
        active.custom_icon = Some(icon);
        active.custom_icon_image = Some(image);
        active.icon_revision += 1;
    });
    apply_desktop_icon(cx, true);
    cx.refresh_windows();
}

pub fn clear_custom_icon(store: &Store, cx: &mut App) {
    custom_icon::clear(store);
    update_active(cx, |active| {
        active.custom_icon = None;
        active.custom_icon_image = None;
        active.icon_revision += 1;
    });
    apply_desktop_icon(cx, true);
    cx.refresh_windows();
}

pub fn system_appearance_changed(appearance: WindowAppearance, cx: &mut App) {
    let system = system_theme(appearance);
    if cx.try_global::<ActiveAppearance>().is_none() || self::system(cx) == system {
        return;
    }
    update_active(cx, |active| {
        active.system = system;
    });
    restyle(cx);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn show_app_icon_on_desktop(cx: &App) {
    apply_desktop_icon(cx, false);
}

#[cfg(target_os = "linux")]
fn apply_desktop_icon(cx: &App, _explicit_change: bool) {
    let is_default = !has_custom_icon(cx) && current(cx).app_icon == appearance::AppIcon::default();
    app_base::linux_desktop::show_app_icon(app_icon_png(cx).into_owned(), is_default);
}

#[cfg(target_os = "macos")]
fn apply_desktop_icon(cx: &App, explicit_change: bool) {
    let dock_png = cx
        .try_global::<ActiveAppearance>()
        .and_then(|active| active.custom_icon.as_ref().map(|icon| icon.dock_png().to_vec()));
    if dock_png.is_some() || explicit_change {
        app_desktop::notify::platform::set_app_icon(dock_png.as_deref(), true);
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn apply_desktop_icon(_cx: &App, _explicit_change: bool) {}

pub fn set_zoom(zoom: f32, store: &Store, cx: &mut App) -> bool {
    let current = current(cx);
    if (current.zoom - zoom).abs() < f32::EPSILON {
        return false;
    }
    let settings = AppearanceSettings { zoom, ..current };
    store_settings(settings, store, cx);
    zoom::set_factor(zoom);
    cx.refresh_windows();
    true
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, MutexGuard};

    use gpui_kit::{TestAppContext, WindowAppearance};
    use store::Store;

    use super::{
        apply_theme_files, current, install, set_color_scheme, set_font, set_theme, set_zoom,
        system_appearance_changed,
    };
    use crate::appearance::{self, AppearanceSettings, FontChoice, ThemeChoice};
    use crate::theme::{self, Shade};

    static THEME_STATE: Mutex<()> = Mutex::new(());

    fn theme_state() -> MutexGuard<'static, ()> {
        THEME_STATE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[gpui_kit::test]
    fn switching_saves_and_applies_live(cx: &mut TestAppContext) {
        let _theme_state = theme_state();
        let store = Store::open_in_memory().expect("in-memory store");
        cx.update(|cx| {
            gpui_kit::init(cx);
            install(&store, cx);
            theme::set_thread_scheme(None);
            theme::set_thread_shade(None);
            assert_eq!(current(cx), AppearanceSettings::default());
            let teams = theme::scheme_by_id("teams").expect("teams scheme");
            set_color_scheme(teams, &store, cx);
            assert_eq!(theme::scheme().id, "teams");
            assert_eq!(theme::accent(), theme::color(teams.dark.accent));
            assert_eq!(appearance::load(&store), current(cx));
            set_theme(ThemeChoice::Light, &store, cx);
            assert_eq!(theme::shade(), Shade::Light);
            assert_eq!(theme::background(), theme::color(teams.light.background));
            assert_eq!(appearance::load(&store).theme, ThemeChoice::Light);
            set_color_scheme(theme::default_scheme(), &store, cx);
            set_theme(ThemeChoice::Dark, &store, cx);
            assert_eq!(theme::scheme().id, "rusty-teams");
            assert_eq!(theme::shade(), Shade::Dark);
        });
    }

    #[gpui_kit::test]
    fn font_choice_is_saved_and_teams_restores_the_bundled_font(cx: &mut TestAppContext) {
        let _theme_state = theme_state();
        let store = Store::open_in_memory().expect("in-memory store");
        cx.update(|cx| {
            gpui_kit::init(cx);
            install(&store, cx);
            assert_eq!(current(cx).font, FontChoice::default());
            set_font(FontChoice::System, &store, cx);
            assert_eq!(appearance::load(&store).font, FontChoice::System);
            set_font(FontChoice::Teams, &store, cx);
            assert_eq!(appearance::load(&store).font, FontChoice::Teams);
            assert_eq!(theme::font_family().as_ref(), "Google Sans Flex");
        });
    }

    #[gpui_kit::test]
    fn a_changed_theme_file_restyles_the_running_app(cx: &mut TestAppContext) {
        let _theme_state = theme_state();
        let store = Store::open_in_memory().expect("in-memory store");
        let file = |text: &str| {
            vec![theme::custom::ThemeSource {
                id: "custom-restyle-test".to_owned(),
                name: "Restyle test".to_owned(),
                theme: theme::custom::ThemeSpec::parse(text).expect("test theme"),
            }]
        };
        cx.update(|cx| {
            gpui_kit::init(cx);
            install(&store, cx);
            apply_theme_files(
                file("background = \"#112233\"\nforeground = \"#e0e0e0\""),
                cx,
            );
            let scheme = theme::scheme_by_id("custom-restyle-test").expect("custom scheme");
            set_color_scheme(scheme, &store, cx);
            assert_eq!(theme::scheme().id, "custom-restyle-test");
            assert_eq!(theme::shade(), Shade::Dark);
            let dark_background = theme::background();

            apply_theme_files(
                file("background = \"#f5f0e0\"\nforeground = \"#202020\""),
                cx,
            );
            assert_eq!(theme::scheme().id, "custom-restyle-test");
            assert_eq!(theme::shade(), Shade::Light);
            assert_ne!(theme::background(), dark_background);
            assert_eq!(current(cx).color_scheme.id, "custom-restyle-test");

            // A file that is gone for a moment leaves the app as it looks.
            let light_background = theme::background();
            apply_theme_files(Vec::new(), cx);
            assert_eq!(theme::scheme().id, "custom-restyle-test");
            assert_eq!(theme::background(), light_background);

            set_color_scheme(theme::default_scheme(), &store, cx);
        });
    }

    #[gpui_kit::test]
    fn a_saved_scheme_whose_file_shows_up_later_is_picked_up(cx: &mut TestAppContext) {
        let _theme_state = theme_state();
        let store = Store::open_in_memory().expect("in-memory store");
        store
            .set_meta("appearance.settings", "color_scheme=custom-late-test")
            .ok();
        cx.update(|cx| {
            gpui_kit::init(cx);
            install(&store, cx);
            assert_eq!(current(cx).pending_scheme, Some("custom-late-test"));
            set_zoom(1.25, &store, cx);
            assert!(
                store
                    .meta("appearance.settings")
                    .unwrap()
                    .unwrap()
                    .contains("color_scheme=custom-late-test")
            );
            apply_theme_files(
                vec![theme::custom::ThemeSource {
                    id: "custom-late-test".to_owned(),
                    name: "Late".to_owned(),
                    theme: theme::custom::ThemeSpec::parse(
                        "background = \"#112233\"\nforeground = \"#e0e0e0\"",
                    )
                    .unwrap(),
                }],
                cx,
            );
            assert_eq!(theme::scheme().id, "custom-late-test");
            assert_eq!(current(cx).pending_scheme, None);
            set_color_scheme(theme::default_scheme(), &store, cx);
            apply_theme_files(Vec::new(), cx);
        });
    }

    #[gpui_kit::test]
    fn follow_os_tracks_the_window_appearance_at_runtime(cx: &mut TestAppContext) {
        let _theme_state = theme_state();
        let store = Store::open_in_memory().expect("in-memory store");
        cx.update(|cx| {
            gpui_kit::init(cx);
            install(&store, cx);
            set_theme(ThemeChoice::FollowOperatingSystem, &store, cx);
            system_appearance_changed(WindowAppearance::Dark, cx);
            assert_eq!(theme::shade(), Shade::Dark);
            system_appearance_changed(WindowAppearance::Light, cx);
            assert_eq!(theme::shade(), Shade::Light);
            set_theme(ThemeChoice::Dark, &store, cx);
            system_appearance_changed(WindowAppearance::Light, cx);
            assert_eq!(theme::shade(), Shade::Dark);
        });
    }

    #[gpui_kit::test]
    fn zoom_is_saved_and_unchanged_steps_report_nothing(cx: &mut TestAppContext) {
        let _theme_state = theme_state();
        let store = Store::open_in_memory().expect("in-memory store");
        cx.update(|cx| {
            gpui_kit::init(cx);
            install(&store, cx);
            assert!(set_zoom(1.25, &store, cx));
            assert!(!set_zoom(1.25, &store, cx));
            assert_eq!(appearance::load(&store).zoom, 1.25);
            assert!(set_zoom(1., &store, cx));
        });
    }

    #[gpui_kit::test]
    fn custom_icon_persists_across_theme_and_zoom_updates(cx: &mut TestAppContext) {
        use super::{
            app_icon_png, clear_custom_icon, has_custom_icon, icon_revision, set_custom_icon,
        };
        use app_base::custom_icon;
        use std::io::Cursor;

        let _theme_state = theme_state();
        let store = Store::open_in_memory().expect("in-memory store");
        let mut raw_png = Vec::new();
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            32,
            32,
            image::Rgba([0, 77, 152, 255]),
        ))
        .write_to(&mut Cursor::new(&mut raw_png), image::ImageFormat::Png)
        .expect("encode test png");
        let prepared = custom_icon::prepare_from_bytes(&raw_png).expect("prepare icon");

        cx.update(|cx| {
            gpui_kit::init(cx);
            install(&store, cx);
            assert!(!has_custom_icon(cx));
            let initial_revision = icon_revision(cx);

            set_custom_icon(prepared.clone(), &store, cx);
            assert!(has_custom_icon(cx));
            assert_eq!(icon_revision(cx), initial_revision + 1);
            assert_eq!(app_icon_png(cx).as_ref(), prepared.ui_png());

            let teams = theme::scheme_by_id("teams").expect("teams scheme");
            set_color_scheme(teams, &store, cx);
            set_theme(ThemeChoice::Light, &store, cx);
            assert!(set_zoom(1.25, &store, cx));
            system_appearance_changed(WindowAppearance::Dark, cx);
            assert!(has_custom_icon(cx));
            assert_eq!(app_icon_png(cx).as_ref(), prepared.ui_png());

            install(&store, cx);
            assert!(has_custom_icon(cx));
            assert_eq!(app_icon_png(cx).as_ref(), prepared.ui_png());

            clear_custom_icon(&store, cx);
            assert!(!has_custom_icon(cx));
            assert_eq!(icon_revision(cx), 1);
            assert_eq!(custom_icon::load(&store), None);
        });
    }
}
