use std::borrow::Cow;
use std::sync::Arc;

use app_base::custom_icon::{self, CustomAppIcon};
use gpui_kit::*;
use store::Store;

use crate::appearance::{self, AppearanceSettings, ChatLayout, SystemTheme, ThemeChoice};
use crate::theme::{self, ColorScheme};
use crate::zoom;

#[derive(Default)]
pub struct ActiveAppearance {
    settings: AppearanceSettings,
    system: SystemTheme,
    custom_icon: Option<CustomAppIcon>,
    custom_icon_image: Option<Arc<Image>>,
    icon_revision: u64,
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

pub fn install(store: &Store, cx: &mut App) {
    let settings = appearance::load(store);
    let system = system_theme(cx.window_appearance());
    let custom_icon = custom_icon::load(store);
    let custom_icon_image = custom_icon
        .as_ref()
        .map(|icon| Arc::new(Image::from_bytes(ImageFormat::Png, icon.ui_png().to_vec())));
    theme::set_active_scheme(settings.color_scheme.id);
    theme::set_active_shade(settings.theme.shade(system));
    zoom::set_factor(settings.zoom);
    cx.set_global(ActiveAppearance {
        settings,
        system,
        custom_icon,
        custom_icon_image,
        icon_revision: 0,
    });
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

fn system(cx: &App) -> SystemTheme {
    cx.try_global::<ActiveAppearance>()
        .map(|active| active.system)
        .unwrap_or_default()
}

fn store_settings(settings: AppearanceSettings, store: &Store, cx: &mut App) {
    appearance::save(store, &settings);
    let (system, custom_icon, custom_icon_image, icon_revision) =
        if let Some(active) = cx.try_global::<ActiveAppearance>() {
            (
                active.system,
                active.custom_icon.clone(),
                active.custom_icon_image.clone(),
                active.icon_revision,
            )
        } else {
            (SystemTheme::default(), None, None, 0)
        };
    cx.set_global(ActiveAppearance {
        settings,
        system,
        custom_icon,
        custom_icon_image,
        icon_revision,
    });
}

fn restyle(cx: &mut App) {
    let active = cx.global::<ActiveAppearance>();
    let shade = active.settings.theme.shade(active.system);
    let scheme = active.settings.color_scheme.id;
    if theme::scheme().id != scheme || theme::shade() != shade {
        theme::set_active_scheme(scheme);
        theme::set_active_shade(shade);
        theme::apply(cx);
    }
    cx.refresh_windows();
}

pub fn set_color_scheme(scheme: &'static ColorScheme, store: &Store, cx: &mut App) {
    let settings = AppearanceSettings {
        color_scheme: scheme,
        ..current(cx)
    };
    store_settings(settings, store, cx);
    restyle(cx);
}

pub fn set_theme(choice: ThemeChoice, store: &Store, cx: &mut App) {
    let settings = AppearanceSettings {
        theme: choice,
        ..current(cx)
    };
    store_settings(settings, store, cx);
    restyle(cx);
}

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
    active.color_scheme.id == theme::FROST_NAVY.id && active.chat_layout == ChatLayout::Slack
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
    store_settings(settings, store, cx);
    restyle(cx);
}

pub fn set_custom_icon(icon: CustomAppIcon, store: &Store, cx: &mut App) {
    custom_icon::save(store, &icon);
    let image = Arc::new(Image::from_bytes(ImageFormat::Png, icon.ui_png().to_vec()));
    let (settings, system, revision) = if let Some(active) = cx.try_global::<ActiveAppearance>() {
        (active.settings, active.system, active.icon_revision + 1)
    } else {
        (AppearanceSettings::default(), SystemTheme::default(), 1)
    };
    cx.set_global(ActiveAppearance {
        settings,
        system,
        custom_icon: Some(icon),
        custom_icon_image: Some(image),
        icon_revision: revision,
    });
    apply_desktop_icon(cx, true);
    cx.refresh_windows();
}

pub fn clear_custom_icon(store: &Store, cx: &mut App) {
    custom_icon::clear(store);
    let (settings, system, revision) = if let Some(active) = cx.try_global::<ActiveAppearance>() {
        (active.settings, active.system, active.icon_revision + 1)
    } else {
        (AppearanceSettings::default(), SystemTheme::default(), 1)
    };
    cx.set_global(ActiveAppearance {
        settings,
        system,
        custom_icon: None,
        custom_icon_image: None,
        icon_revision: revision,
    });
    apply_desktop_icon(cx, true);
    cx.refresh_windows();
}

pub fn system_appearance_changed(appearance: WindowAppearance, cx: &mut App) {
    let system = system_theme(appearance);
    if cx.try_global::<ActiveAppearance>().is_none() || self::system(cx) == system {
        return;
    }
    let active = cx.global::<ActiveAppearance>();
    let settings = active.settings;
    let custom_icon = active.custom_icon.clone();
    let custom_icon_image = active.custom_icon_image.clone();
    let icon_revision = active.icon_revision;
    cx.set_global(ActiveAppearance {
        settings,
        system,
        custom_icon,
        custom_icon_image,
        icon_revision,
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
        app_base::notify::platform::set_app_icon(dock_png.as_deref(), true);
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
        current, install, set_color_scheme, set_theme, set_zoom, system_appearance_changed,
    };
    use crate::appearance::{self, AppearanceSettings, ThemeChoice};
    use crate::theme::{self, Shade};

    /// The active scheme and shade are process-wide (`theme::set_active_scheme` and
    /// friends), and every test here writes and reads them end to end. The harness
    /// runs tests in parallel threads, so without this lock a sibling `install()`
    /// resets the scheme to the default between one test's write and its assertion.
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
