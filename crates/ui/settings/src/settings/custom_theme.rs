use app_ui_kit::custom_theme::{
    self, BLUR_MAX, BLUR_MIN, CURATED_ACCENTS, CustomThemePreset, DIM_OPACITY_MAX, DIM_OPACITY_MIN,
    SURFACE_OPACITY_MAX, SURFACE_OPACITY_MIN,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::views::settings_rows::{ROW_INSET, caption, radio, row, text_button, titled};
use crate::active_appearance::{self, ActiveAppearance};
use crate::app_state::AppState;
use crate::i18n::tr;
use crate::theme;
use crate::views::widgets::icon;

const TILE_WIDTH: f32 = 168.;
const TILE_PADDING: f32 = 8.;
const TILE_GAP: f32 = 12.;
const TILE_RADIUS: f32 = 12.;
const PREVIEW_HEIGHT: f32 = 96.;
const PREVIEW_RADIUS: f32 = TILE_RADIUS - TILE_PADDING;
const LIVE_PREVIEW_HEIGHT: f32 = 136.;
const SWATCH_SIZE: f32 = 24.;

pub struct CustomThemeStudio {
    app: Entity<AppState>,
    blur_slider: Entity<SliderState>,
    opacity_slider: Entity<SliderState>,
    dim_slider: Entity<SliderState>,
    name_input: Entity<InputState>,
    synced_preset_id: Option<String>,
    pending_blur: f32,
    pending_opacity: f32,
    pending_dim: f32,
    _subscriptions: Vec<Subscription>,
}

impl CustomThemeStudio {
    pub fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let active = active_appearance::active_custom_theme(cx);
        let init_blur = active
            .as_ref()
            .map_or(custom_theme::DEFAULT_BLUR, |p| p.blur_radius);
        let init_opacity = active
            .as_ref()
            .map_or(custom_theme::DEFAULT_SURFACE_OPACITY, |p| p.surface_opacity);
        let init_dim = active
            .as_ref()
            .map_or(custom_theme::DEFAULT_DIM_OPACITY, |p| p.dim_opacity);
        let init_name = active.as_ref().map_or_else(String::new, |p| p.name.clone());
        let synced_preset_id = active.as_ref().map(|p| p.id.clone());

        let blur_slider = cx.new(|_| {
            SliderState::new()
                .min(BLUR_MIN)
                .max(BLUR_MAX)
                .step(1.0)
                .default_value(init_blur)
        });
        let opacity_slider = cx.new(|_| {
            SliderState::new()
                .min((SURFACE_OPACITY_MIN * 100.0).round())
                .max((SURFACE_OPACITY_MAX * 100.0).round())
                .step(1.0)
                .default_value((init_opacity * 100.0).round())
        });
        let dim_slider = cx.new(|_| {
            SliderState::new()
                .min((DIM_OPACITY_MIN * 100.0).round())
                .max((DIM_OPACITY_MAX * 100.0).round())
                .step(1.0)
                .default_value((init_dim * 100.0).round())
        });
        let name_input = cx.new(|cx| {
            let mut state = InputState::new(window, cx)
                .placeholder(tr("settings.appearance.custom_theme_name"));
            if !init_name.is_empty() {
                state.set_value(init_name, window, cx);
            }
            state
        });

        let subscriptions = vec![
            cx.observe_global::<ActiveAppearance>(|this, cx| {
                cx.notify();
                let _ = this;
            }),
            cx.subscribe(&blur_slider, |this, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(val) => {
                    this.pending_blur = val.end().clamp(BLUR_MIN, BLUR_MAX);
                    cx.notify();
                }
                SliderEvent::Release(val) => {
                    let blur = val.end().clamp(BLUR_MIN, BLUR_MAX);
                    this.pending_blur = blur;
                    let store = this.app.read(cx).store.clone();
                    active_appearance::set_custom_theme_blur(blur, &store, cx);
                    cx.notify();
                }
            }),
            cx.subscribe(
                &opacity_slider,
                |this, _, event: &SliderEvent, cx| match event {
                    SliderEvent::Change(val) => {
                        let opacity = (val.end() / 100.0)
                            .clamp(SURFACE_OPACITY_MIN, SURFACE_OPACITY_MAX);
                        this.pending_opacity = opacity;
                        active_appearance::preview_custom_theme_opacity(
                            opacity,
                            this.pending_dim,
                            cx,
                        );
                        cx.notify();
                    }
                    SliderEvent::Release(val) => {
                        let opacity = (val.end() / 100.0)
                            .clamp(SURFACE_OPACITY_MIN, SURFACE_OPACITY_MAX);
                        this.pending_opacity = opacity;
                        active_appearance::preview_custom_theme_opacity(
                            opacity,
                            this.pending_dim,
                            cx,
                        );
                        let store = this.app.read(cx).store.clone();
                        active_appearance::commit_custom_theme_tuning(&store, cx);
                        cx.notify();
                    }
                },
            ),
            cx.subscribe(&dim_slider, |this, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(val) => {
                    let dim = (val.end() / 100.0).clamp(DIM_OPACITY_MIN, DIM_OPACITY_MAX);
                    this.pending_dim = dim;
                    active_appearance::preview_custom_theme_opacity(
                        this.pending_opacity,
                        dim,
                        cx,
                    );
                    cx.notify();
                }
                SliderEvent::Release(val) => {
                    let dim = (val.end() / 100.0).clamp(DIM_OPACITY_MIN, DIM_OPACITY_MAX);
                    this.pending_dim = dim;
                    active_appearance::preview_custom_theme_opacity(
                        this.pending_opacity,
                        dim,
                        cx,
                    );
                    let store = this.app.read(cx).store.clone();
                    active_appearance::commit_custom_theme_tuning(&store, cx);
                    cx.notify();
                }
            }),
            cx.subscribe(&name_input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.save_name(cx);
                }
            }),
        ];

        Self {
            app,
            blur_slider,
            opacity_slider,
            dim_slider,
            name_input,
            synced_preset_id,
            pending_blur: init_blur,
            pending_opacity: init_opacity,
            pending_dim: init_dim,
            _subscriptions: subscriptions,
        }
    }

    fn sync_from_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = active_appearance::active_custom_theme(cx);
        let next_id = active.as_ref().map(|p| p.id.clone());
        if next_id == self.synced_preset_id {
            return;
        }
        self.synced_preset_id = next_id;
        if let Some(preset) = active {
            self.pending_blur = preset.blur_radius;
            self.pending_opacity = preset.surface_opacity;
            self.pending_dim = preset.dim_opacity;
            self.blur_slider
                .update(cx, |s, cx| s.set_value(preset.blur_radius, window, cx));
            self.opacity_slider.update(cx, |s, cx| {
                s.set_value((preset.surface_opacity * 100.0).round(), window, cx)
            });
            self.dim_slider.update(cx, |s, cx| {
                s.set_value((preset.dim_opacity * 100.0).round(), window, cx)
            });
            let name = preset.name;
            self.name_input
                .update(cx, |s, cx| s.set_value(name, window, cx));
        }
    }

    fn save_name(&mut self, cx: &mut Context<Self>) {
        let Some(preset_id) = self.synced_preset_id.clone() else {
            return;
        };
        let value = self.name_input.read(cx).value().to_string();
        let store = self.app.read(cx).store.clone();
        active_appearance::rename_custom_theme(&preset_id, &value, &store, cx);
    }

    fn upload_image(&self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        let app = self.app.clone();
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let imported = cx
                .background_executor()
                .spawn(async move { custom_theme::import_preset_from_path(&path) })
                .await;
            cx.update(|cx| match imported {
                Ok((preset, wallpaper_jpeg, thumb_jpeg)) => {
                    let store = app.read(cx).store.clone();
                    if let Err(err) = active_appearance::add_and_activate_custom_theme(
                        preset,
                        wallpaper_jpeg,
                        thumb_jpeg,
                        &store,
                        cx,
                    ) {
                        app.update(cx, |state, cx| {
                            state.raise_notice(tr(err.locale_key()), None, cx);
                        });
                    }
                }
                Err(err) => {
                    app.update(cx, |state, cx| {
                        state.raise_notice(tr(err.locale_key()), None, cx);
                    });
                }
            });
        })
        .detach();
    }

    fn reset_tuning(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.app.read(cx).store.clone();
        active_appearance::reset_custom_theme_tuning(&store, cx);
        self.pending_blur = custom_theme::DEFAULT_BLUR;
        self.pending_opacity = custom_theme::DEFAULT_SURFACE_OPACITY;
        self.pending_dim = custom_theme::DEFAULT_DIM_OPACITY;
        self.blur_slider.update(cx, |s, cx| {
            s.set_value(custom_theme::DEFAULT_BLUR, window, cx)
        });
        self.opacity_slider.update(cx, |s, cx| {
            s.set_value(
                (custom_theme::DEFAULT_SURFACE_OPACITY * 100.0).round(),
                window,
                cx,
            )
        });
        self.dim_slider.update(cx, |s, cx| {
            s.set_value(
                (custom_theme::DEFAULT_DIM_OPACITY * 100.0).round(),
                window,
                cx,
            )
        });
        cx.notify();
    }
}

impl Render for CustomThemeStudio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_from_active(window, cx);
        let library = active_appearance::custom_themes(cx);
        let active = library.active().cloned();
        let has_active = active.is_some();

        let app_for_disable = self.app.clone();
        let header_row = row()
            .child(titled(
                tr("settings.appearance.custom_theme"),
                tr("settings.appearance.custom_theme_detail"),
                theme::text_muted(),
            ))
            .child(
                h_flex()
                    .flex_none()
                    .gap(px(8.))
                    .child(
                        text_button(
                            "settings-custom-theme-upload",
                            tr("settings.appearance.custom_theme_upload"),
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.upload_image(cx))),
                    )
                    .when(has_active, |actions| {
                        actions.child(
                            text_button(
                                "settings-custom-theme-disable",
                                tr("settings.appearance.custom_theme_disable"),
                            )
                            .on_click(move |_, _, cx| {
                                let store = app_for_disable.read(cx).store.clone();
                                active_appearance::clear_active_custom_theme(&store, cx);
                            }),
                        )
                    }),
            );

        let presets_grid = (!library.presets.is_empty()).then(|| {
            let active_id = library.active_id.clone();
            let tiles = library.presets.iter().map(|preset| {
                let id = preset.id.clone();
                let id_activate = id.clone();
                let id_delete = id.clone();
                let is_selected = active_id.as_deref() == Some(id.as_str());
                let thumb = active_appearance::preset_thumbnail(&id, cx);
                let app_activate = self.app.clone();
                let app_delete = self.app.clone();
                preset_tile(
                    preset,
                    is_selected,
                    thumb,
                    move |cx| {
                        let store = app_activate.read(cx).store.clone();
                        active_appearance::activate_custom_theme(&id_activate, &store, cx);
                    },
                    move |cx| {
                        let store = app_delete.read(cx).store.clone();
                        active_appearance::delete_custom_theme(&id_delete, &store, cx);
                    },
                )
            });
            h_flex()
                .w_full()
                .px(px(ROW_INSET))
                .pb(px(12.))
                .flex_wrap()
                .gap(px(TILE_GAP))
                .children(tiles)
        });

        let customizer = active.map(|preset| {
            let wallpaper = active_appearance::wallpaper(cx)
                .map(|(img, _)| img)
                .or_else(|| active_appearance::preset_thumbnail(&preset.id, cx));
            self.render_customizer(&preset, wallpaper, cx)
        });

        v_flex()
            .w_full()
            .child(caption(tr("settings.caption.custom_theme")))
            .child(header_row)
            .children(presets_grid)
            .children(customizer)
    }
}

impl CustomThemeStudio {
    fn render_customizer(
        &self,
        preset: &CustomThemePreset,
        wallpaper: Option<std::sync::Arc<Image>>,
        cx: &mut Context<Self>,
    ) -> Div {
        let preview = live_preview(
            preset,
            wallpaper,
            self.pending_opacity,
            self.pending_dim,
        );
        let id_for_delete = preset.id.clone();
        let app_for_delete = self.app.clone();
        let app_for_auto = self.app.clone();
        let auto_accent = preset.auto_accent();

        let extracted_swatches = preset.extracted_accents.iter().copied().map(|hex| {
            let app = self.app.clone();
            swatch_button(
                format!("custom-accent-extracted-{hex:06x}"),
                hex,
                preset.accent_hex == hex,
                move |cx| {
                    let store = app.read(cx).store.clone();
                    active_appearance::set_custom_theme_accent(hex, &store, cx);
                },
            )
        });

        let curated_swatches = CURATED_ACCENTS.into_iter().map(|hex| {
            let app = self.app.clone();
            swatch_button(
                format!("custom-accent-curated-{hex:06x}"),
                hex,
                preset.accent_hex == hex,
                move |cx| {
                    let store = app.read(cx).store.clone();
                    active_appearance::set_custom_theme_accent(hex, &store, cx);
                },
            )
        });

        v_flex()
            .mx(px(ROW_INSET))
            .mb(px(12.))
            .p(px(14.))
            .gap(px(14.))
            .rounded(px(10.))
            .bg(theme::surface_opaque())
            .border_1()
            .border_color(theme::border())
            .child(preview)
            .child(
                h_flex()
                    .w_full()
                    .gap(px(8.))
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px(px(10.))
                            .py(px(4.))
                            .rounded(px(6.))
                            .bg(theme::popup())
                            .border_1()
                            .border_color(theme::border())
                            .child(Input::new(&self.name_input).appearance(false).bordered(false)),
                    )
                    .child(
                        text_button(
                            "settings-custom-theme-save-name",
                            tr("settings.appearance.custom_theme_save_name"),
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.save_name(cx))),
                    )
                    .child(
                        text_button(
                            "settings-custom-theme-delete",
                            tr("settings.appearance.custom_theme_delete"),
                        )
                        .on_click(move |_, _, cx| {
                            let store = app_for_delete.read(cx).store.clone();
                            active_appearance::delete_custom_theme(&id_for_delete, &store, cx);
                        }),
                    ),
            )
            .child(
                v_flex()
                    .w_full()
                    .gap(px(8.))
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text())
                                    .child(tr("settings.appearance.custom_theme_accent")),
                            )
                            .child(
                                text_button(
                                    "settings-custom-theme-accent-auto",
                                    tr("settings.appearance.custom_theme_accent_auto"),
                                )
                                .on_click(move |_, _, cx| {
                                    let store = app_for_auto.read(cx).store.clone();
                                    active_appearance::set_custom_theme_accent(
                                        auto_accent,
                                        &store,
                                        cx,
                                    );
                                }),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .flex_wrap()
                            .gap(px(8.))
                            .items_center()
                            .children(extracted_swatches)
                            .child(div().w(px(1.)).h(px(18.)).bg(theme::border_strong()))
                            .children(curated_swatches),
                    ),
            )
            .child(slider_row(
                tr("settings.appearance.custom_theme_blur"),
                format!("{} px", self.pending_blur.round() as i32),
                &self.blur_slider,
            ))
            .child(slider_row(
                tr("settings.appearance.custom_theme_opacity"),
                format!("{}%", (self.pending_opacity * 100.0).round() as i32),
                &self.opacity_slider,
            ))
            .child(slider_row(
                tr("settings.appearance.custom_theme_dim"),
                format!("{}%", (self.pending_dim * 100.0).round() as i32),
                &self.dim_slider,
            ))
            .child(
                h_flex().w_full().justify_end().child(
                    text_button(
                        "settings-custom-theme-reset",
                        tr("settings.appearance.custom_theme_reset"),
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.reset_tuning(window, cx))),
                ),
            )
    }
}

fn preset_tile(
    preset: &CustomThemePreset,
    selected: bool,
    thumb: Option<std::sync::Arc<Image>>,
    on_select: impl Fn(&mut App) + 'static,
    on_delete: impl Fn(&mut App) + 'static,
) -> Stateful<Div> {
    let (dark, light) = preset.palettes();
    let palette = if theme::shade().is_dark() { dark } else { light };
    let dim_color = if theme::shade().is_dark() {
        rgb(0x000000).opacity(preset.dim_opacity)
    } else {
        rgb(0xffffff).opacity(preset.dim_opacity)
    };
    let surface_fill = theme::color(palette.surface).opacity(preset.surface_opacity);
    let accent_fill = theme::color(palette.accent);
    let bubble_other = theme::color(palette.bubble_other).opacity(preset.surface_opacity.min(0.95));
    let bubble_own = theme::color(palette.bubble_own).opacity(preset.surface_opacity.min(0.95));

    let preview = div()
        .relative()
        .w_full()
        .h(px(PREVIEW_HEIGHT))
        .rounded(px(PREVIEW_RADIUS))
        .overflow_hidden()
        .bg(theme::color(palette.background))
        .when_some(thumb, |frame, image| {
            frame.child(
                img(image)
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            )
        })
        .child(div().absolute().top_0().left_0().size_full().bg(dim_color))
        .child(
            h_flex()
                .relative()
                .size_full()
                .p(px(6.))
                .gap(px(6.))
                .child(
                    v_flex()
                        .w(px(14.))
                        .h_full()
                        .gap(px(4.))
                        .items_center()
                        .child(
                            div()
                                .size(px(10.))
                                .rounded(px(3.))
                                .bg(surface_fill),
                        )
                        .child(div().size(px(10.)).rounded(px(3.)).bg(accent_fill)),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .h_full()
                        .p(px(8.))
                        .gap(px(6.))
                        .rounded(px(6.))
                        .bg(surface_fill)
                        .child(
                            div()
                                .w(px(58.))
                                .h(px(10.))
                                .rounded(px(5.))
                                .bg(bubble_other),
                        )
                        .child(
                            h_flex().justify_end().child(
                                div()
                                    .w(px(48.))
                                    .h(px(10.))
                                    .rounded(px(5.))
                                    .bg(bubble_own),
                            ),
                        )
                        .child(
                            h_flex()
                                .justify_end()
                                .child(div().size(px(12.)).rounded_full().bg(accent_fill)),
                        ),
                ),
        )
        .child(
            div()
                .id(SharedString::from(format!("custom-theme-del-{}", preset.id)))
                .absolute()
                .top(px(4.))
                .right(px(4.))
                .size(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(rgb(0x000000).opacity(0.55))
                .cursor_pointer()
                .hover(|btn| btn.bg(rgb(0x000000).opacity(0.80)))
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    on_delete(cx);
                })
                .child(icon(IconName::X, 11., rgb(0xffffff).into())),
        );

    v_flex()
        .id(SharedString::from(format!("settings-custom-theme-{}", preset.id)))
        .w(px(TILE_WIDTH))
        .flex_none()
        .p(px(TILE_PADDING))
        .gap(px(TILE_PADDING))
        .rounded(px(TILE_RADIUS))
        .bg(theme::surface_opaque())
        .border_1()
        .border_color(if selected {
            theme::accent()
        } else {
            theme::border()
        })
        .cursor_pointer()
        .hover(|tile| tile.bg(theme::popup_hover()))
        .on_click(move |_, _, cx| on_select(cx))
        .child(preview)
        .child(
            h_flex()
                .w_full()
                .px(px(TILE_PADDING / 2.))
                .pb(px(TILE_PADDING / 2.))
                .gap(px(6.))
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(13.))
                        .line_height(px(18.))
                        .text_color(theme::text())
                        .child(preset.name.clone()),
                )
                .child(radio(selected)),
        )
}

fn live_preview(
    preset: &CustomThemePreset,
    wallpaper: Option<std::sync::Arc<Image>>,
    opacity: f32,
    dim: f32,
) -> Div {
    let (dark, light) = preset.palettes();
    let palette = if theme::shade().is_dark() { dark } else { light };
    let dim_color = if theme::shade().is_dark() {
        rgb(0x000000).opacity(dim)
    } else {
        rgb(0xffffff).opacity(dim)
    };
    let chrome = theme::color(palette.background).opacity((opacity * 0.65).min(0.85));
    let surface = theme::color(palette.surface).opacity(opacity);
    let raised = theme::color(palette.surface_raised).opacity((opacity + 0.08).min(1.0));
    let accent = theme::color(palette.accent);
    let bubble_other = theme::color(palette.bubble_other).opacity((opacity + 0.06).min(1.0));
    let bubble_own = theme::color(palette.bubble_own).opacity((opacity + 0.08).min(1.0));

    div()
        .relative()
        .w_full()
        .h(px(LIVE_PREVIEW_HEIGHT))
        .rounded(px(8.))
        .overflow_hidden()
        .bg(theme::color(palette.background))
        .border_1()
        .border_color(theme::border())
        .when_some(wallpaper, |frame, image| {
            frame.child(
                img(image)
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            )
        })
        .child(div().absolute().top_0().left_0().size_full().bg(dim_color))
        .child(
            v_flex()
                .relative()
                .size_full()
                .child(
                    h_flex()
                        .h(px(22.))
                        .px(px(10.))
                        .gap(px(5.))
                        .items_center()
                        .bg(chrome)
                        .child(div().size(px(7.)).rounded_full().bg(rgb(0xff5f57)))
                        .child(div().size(px(7.)).rounded_full().bg(rgb(0xfebc2e)))
                        .child(div().size(px(7.)).rounded_full().bg(rgb(0x28c840))),
                )
                .child(
                    h_flex()
                        .flex_1()
                        .min_h_0()
                        .p(px(6.))
                        .gap(px(6.))
                        .child(
                            v_flex()
                                .w(px(22.))
                                .h_full()
                                .py(px(6.))
                                .gap(px(6.))
                                .items_center()
                                .rounded(px(6.))
                                .bg(chrome)
                                .child(div().size(px(10.)).rounded(px(3.)).bg(accent))
                                .child(div().size(px(10.)).rounded(px(3.)).bg(raised))
                                .child(div().size(px(10.)).rounded(px(3.)).bg(raised)),
                        )
                        .child(
                            v_flex()
                                .w(px(132.))
                                .h_full()
                                .p(px(8.))
                                .gap(px(6.))
                                .rounded(px(6.))
                                .bg(surface)
                                .child(div().w_full().h(px(16.)).rounded(px(4.)).bg(raised))
                                .child(div().w(px(90.)).h(px(12.)).rounded(px(4.)).bg(bubble_other))
                                .child(div().w(px(104.)).h(px(12.)).rounded(px(4.)).bg(bubble_other)),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .h_full()
                                .p(px(10.))
                                .gap(px(8.))
                                .justify_between()
                                .rounded(px(6.))
                                .bg(surface)
                                .child(
                                    v_flex()
                                        .gap(px(6.))
                                        .child(
                                            div()
                                                .w(px(140.))
                                                .h(px(14.))
                                                .rounded(px(7.))
                                                .bg(bubble_other),
                                        )
                                        .child(
                                            h_flex().justify_end().child(
                                                div()
                                                    .w(px(116.))
                                                    .h(px(14.))
                                                    .rounded(px(7.))
                                                    .bg(bubble_own),
                                            ),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .w_full()
                                        .gap(px(6.))
                                        .items_center()
                                        .child(
                                            div()
                                                .flex_1()
                                                .h(px(20.))
                                                .rounded(px(6.))
                                                .bg(raised),
                                        )
                                        .child(div().size(px(20.)).rounded(px(6.)).bg(accent)),
                                ),
                        ),
                ),
        )
}

fn swatch_button(
    id: String,
    hex: u32,
    selected: bool,
    on_click: impl Fn(&mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(SharedString::from(id))
        .size(px(SWATCH_SIZE))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .border_2()
        .border_color(if selected {
            theme::text_strong()
        } else {
            transparent_black()
        })
        .hover(|el| el.border_color(theme::text_muted()))
        .on_click(move |_, _, cx| on_click(cx))
        .child(
            div()
                .size(px(SWATCH_SIZE - 6.))
                .rounded_full()
                .bg(theme::color(hex))
                .border_1()
                .border_color(rgb(0x000000).opacity(0.20)),
        )
}

fn slider_row(label: String, value_label: String, state: &Entity<SliderState>) -> Div {
    v_flex()
        .w_full()
        .gap(px(6.))
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text())
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::text_muted())
                        .child(value_label),
                ),
        )
        .child(Slider::new(state).horizontal())
}
