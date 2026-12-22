//! Frost Navy Xmas decorations: falling snow, a string of twinkling lights under the title bar, Santa
//! hats, holly, ornaments, a candy cane selection, snow on the list's top edge and snowy pines at its foot.
//! Santa flies a lap over the window now and then. Look only: nothing here takes clicks or changes what a
//! screen holds.

mod santa;

use std::f32::consts::TAU;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use gpui_kit::component::v_flex;
use gpui_kit::*;

use super::title_bar::TITLE_BAR_HEIGHT;

const FRAME: Duration = Duration::from_millis(33);
/// Frame time while Santa is on screen, so his gallop stays smooth.
const SANTA_FRAME: Duration = Duration::from_millis(16);
const FLAKE_SPACING: f32 = 24.;
const MAX_FLAKES: usize = 55;
const BULBS: usize = 28;
const BULB_PERIOD: f32 = 2.8;
const BULB_COLORS: [u32; 4] = [0xf2c744, 0xe01e5a, 0x2bac76, 0xfff3c4];
const SWAY: f32 = 0.32 / 0.012;
const HAT_SIZE: f32 = 16.;
const WIRE_SAG: f32 = 7.;
/// Red of the candy cane selection and the ornaments.
pub const CANDY_RED: u32 = 0xc92a42;
/// Green of the active filter pills.
pub const PINE_GREEN: u32 = 0x1f7a52;
const ORNAMENT_GOLD: u32 = 0xf2c744;
const SNOW_WHITE: u32 = 0xf4f8ff;
const PINE_SHADOW: u32 = 0x16304f;
const PINE_RIDGE_HEIGHT: f32 = 90.;
const SNOW_CAP_HEIGHT: f32 = 14.;

/// The Frost Navy Xmas look is on.
pub fn enabled(cx: &App) -> bool {
    crate::active_appearance::is_frost_navy_xmas(cx)
}

/// Messages are drawn flat, left aligned and without bubbles, as in the Slack layout.
pub fn flat_layout(cx: &App) -> bool {
    crate::active_appearance::current(cx).chat_layout == crate::appearance::ChatLayout::Slack
}

/// The Frost Navy colours are active, so lists draw their selection as a solid Slack-style highlight.
/// Reads the active scheme, so views that hold no `App` can ask too.
pub fn slack_selection() -> bool {
    crate::theme::scheme().id == crate::theme::FROST_NAVY.id
}

/// A Santa hat for a page title while the Xmas look is on.
pub fn santa_hat(cx: &App) -> Option<AnyElement> {
    enabled(cx).then(|| {
        img(santa_hat_image())
            .size(px(HAT_SIZE))
            .flex_none()
            .ml(px(4.))
            .into_any_element()
    })
}

/// A small Santa hat tilted over the top left of an avatar or icon of `size`. The parent must be relative.
pub fn hat_on(size: f32) -> AnyElement {
    let hat = (size * 0.7).round();
    img(santa_hat_image())
        .absolute()
        .top(px(-hat * 0.55))
        .left(px(-hat * 0.2))
        .size(px(hat))
        .into_any_element()
}

/// A holly sprig in front of a section title.
pub fn holly() -> AnyElement {
    img(svg_image(
        &HOLLY,
        include_bytes!("../../../../app/assets/symbols/xmas-holly.svg"),
    ))
    .w(px(16.))
    .h(px(12.))
    .flex_none()
    .into_any_element()
}

/// A red bauble with a gold cap, standing in for the unread dot.
pub fn ornament() -> AnyElement {
    v_flex()
        .flex_none()
        .items_center()
        .child(
            div()
                .w(px(4.))
                .h(px(2.))
                .rounded(px(1.))
                .bg(rgb(ORNAMENT_GOLD)),
        )
        .child(
            div()
                .size(px(9.))
                .rounded_full()
                .bg(rgb(CANDY_RED))
                .border_1()
                .border_color(hsla(0., 1., 0.85, 0.35)),
        )
        .into_any_element()
}

/// Red and white diagonal stripes along the left edge of the selected row, like a candy cane.
pub fn candy_stripe() -> AnyElement {
    canvas(
        |_, _, _| {},
        |bounds, _, window, _| {
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                window.paint_quad(fill(bounds, rgb(SNOW_WHITE)).corner_radii(px(2.)));
                let width = f32::from(bounds.size.width);
                let height = f32::from(bounds.size.height);
                let mut y = -width;
                while y < height + width {
                    let mut builder = PathBuilder::fill();
                    let top = bounds.top() + px(y);
                    builder.move_to(point(bounds.left(), top + px(width)));
                    builder.line_to(point(bounds.right(), top));
                    builder.line_to(point(bounds.right(), top + px(3.)));
                    builder.line_to(point(bounds.left(), top + px(width + 3.)));
                    builder.close();
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, rgb(CANDY_RED));
                    }
                    y += 6.;
                }
            });
        },
    )
    .absolute()
    .left(px(0.))
    .top(px(4.))
    .bottom(px(4.))
    .w(px(4.))
    .into_any_element()
}

/// Snow lying on the top edge of a list island: a band with a scalloped lower edge.
pub fn snow_cap() -> AnyElement {
    canvas(
        |_, _, _| {},
        |bounds, _, window, _| {
            let color = Hsla::from(rgb(SNOW_WHITE)).opacity(0.9);
            let width = f32::from(bounds.size.width);
            window.paint_quad(fill(
                Bounds::new(bounds.origin, size(bounds.size.width, px(4.))),
                color,
            ));
            let mut x = 4.;
            let mut index = 0;
            while x < width - 4. {
                let radius = 3. + noise(index, 11) * 4.;
                let center = point(
                    bounds.left() + px(x + radius),
                    bounds.top() + px(4. + noise(index, 12) * 2.),
                );
                dot(center, radius, color, window);
                x += radius * 1.7;
                index += 1;
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .w_full()
    .h(px(SNOW_CAP_HEIGHT))
    .into_any_element()
}

/// Faint snowy pines and a snow drift at the foot of a list island, drawn behind the rows.
pub fn pine_ridge() -> AnyElement {
    canvas(
        |_, _, _| {},
        |bounds, _, window, _| {
            let width = f32::from(bounds.size.width);
            let left = bounds.left();
            let bottom = bounds.bottom();
            // Each pine: centre as a share of the width, half width, height.
            let pines = [
                (0.08, 20., 50.),
                (0.21, 28., 68.),
                (0.35, 20., 40.),
                (0.64, 26., 60.),
                (0.76, 20., 38.),
                (0.9, 28., 64.),
            ];
            for (share, half, height) in pines {
                let centre = left + px(width * share);
                let mut tree = PathBuilder::fill();
                tree.move_to(point(centre - px(half), bottom));
                tree.line_to(point(centre, bottom - px(height)));
                tree.line_to(point(centre + px(half), bottom));
                tree.close();
                if let Ok(path) = tree.build() {
                    window.paint_path(path, Hsla::from(rgb(PINE_SHADOW)).opacity(0.9));
                }
                let tip = height * 0.22;
                let tip_half = half * 0.22;
                let mut snow = PathBuilder::fill();
                snow.move_to(point(centre - px(tip_half), bottom - px(height - tip)));
                snow.line_to(point(centre, bottom - px(height)));
                snow.line_to(point(centre + px(tip_half), bottom - px(height - tip)));
                snow.close();
                if let Ok(path) = snow.build() {
                    window.paint_path(path, Hsla::from(rgb(SNOW_WHITE)).opacity(0.7));
                }
            }
            let mut drift = PathBuilder::fill();
            drift.move_to(point(left, bottom));
            drift.line_to(point(left, bottom - px(14.)));
            drift.curve_to(
                point(left + px(width * 0.5), bottom - px(12.)),
                point(left + px(width * 0.25), bottom - px(24.)),
            );
            drift.curve_to(
                point(left + px(width), bottom - px(16.)),
                point(left + px(width * 0.75), bottom - px(4.)),
            );
            drift.line_to(point(left + px(width), bottom));
            drift.close();
            if let Ok(path) = drift.build() {
                window.paint_path(path, Hsla::from(rgb(0xdce7f7)).opacity(0.5));
            }
        },
    )
    .absolute()
    .bottom_0()
    .left_0()
    .w_full()
    .h(px(PINE_RIDGE_HEIGHT))
    .into_any_element()
}

static SANTA_HAT: OnceLock<Arc<Image>> = OnceLock::new();
static HOLLY: OnceLock<Arc<Image>> = OnceLock::new();

fn santa_hat_image() -> Arc<Image> {
    svg_image(
        &SANTA_HAT,
        include_bytes!("../../../../app/assets/symbols/xmas-santa-hat.svg"),
    )
}

fn svg_image(cell: &'static OnceLock<Arc<Image>>, bytes: &'static [u8]) -> Arc<Image> {
    cell.get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Svg, bytes.to_vec())))
        .clone()
}

/// Snow and lights over the whole window. Redraws itself while the Xmas look is on and motion is allowed.
pub struct XmasOverlay {
    started: Instant,
    /// Picks Santa's routes, so each launch flies a different sequence.
    seed: u32,
    /// Santa was on screen in the last frame.
    santa: bool,
    /// Whether the last frame drew decorations, so turning the look off clears them once.
    drawn: bool,
    _ticker: Task<()>,
}

impl XmasOverlay {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let ticker = cx.spawn(async move |this, cx| {
            let mut wait = FRAME;
            loop {
                cx.background_executor().timer(wait).await;
                let next = this.update(cx, |overlay, cx| {
                    if overlay.drawn || (enabled(cx) && !cx.reduce_motion()) {
                        cx.notify();
                    }
                    if overlay.santa { SANTA_FRAME } else { FRAME }
                });
                match next {
                    Ok(next) => wait = next,
                    Err(_) => break,
                }
            }
        });
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.subsec_nanos());
        Self {
            started: Instant::now(),
            seed,
            santa: false,
            drawn: false,
            _ticker: ticker,
        }
    }
}

impl Render for XmasOverlay {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drawn = enabled(cx) && !cx.reduce_motion();
        self.santa = false;
        if !self.drawn {
            return div().into_any_element();
        }
        let seconds = self.started.elapsed().as_secs_f32();
        let seed = self.seed;
        self.santa = santa::active(seconds);
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                paint_snow(bounds, seconds, window);
                paint_lights(bounds, seconds, window);
                santa::paint(bounds, seconds, seed, window);
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element()
    }
}

/// A fixed pseudo random number in 0..1 for flake `index`, so a flake keeps its lane between frames.
fn noise(index: usize, salt: u32) -> f32 {
    let mut value = (index as u32)
        .wrapping_mul(0x9e37_79b9)
        .wrapping_add(salt.wrapping_mul(0x85eb_ca6b));
    value ^= value >> 15;
    value = value.wrapping_mul(0x2c1b_3c6d);
    value ^= value >> 12;
    (value & 0xffff) as f32 / 65_535.
}

fn dot(center: Point<Pixels>, radius: f32, color: Hsla, window: &mut Window) {
    let side = px(radius * 2.);
    window.paint_quad(
        fill(
            Bounds::new(
                point(center.x - px(radius), center.y - px(radius)),
                size(side, side),
            ),
            color,
        )
        .corner_radii(px(radius)),
    );
}

/// Flakes fall at their own speed and sway sideways, as in the mockup's canvas loop run at 60 frames a second.
fn paint_snow(bounds: Bounds<Pixels>, seconds: f32, window: &mut Window) {
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    let count = MAX_FLAKES.min((width / FLAKE_SPACING) as usize);
    let span = height + 12.;
    for index in 0..count {
        let radius = 1.1 + noise(index, 1) * 2.1;
        let speed = (0.35 + noise(index, 2) * 0.65) * 60.;
        let alpha = 0.22 + noise(index, 3) * 0.45;
        let phase = noise(index, 4) * TAU + seconds * 0.012 * 60.;
        let x = noise(index, 5) * width - phase.cos() * SWAY;
        let y = (noise(index, 6) * span + seconds * speed) % span - 6.;
        dot(
            point(bounds.left() + px(x), bounds.top() + px(y)),
            radius,
            hsla(0., 0., 1., alpha),
            window,
        );
    }
}

/// A wire sagging between hooks under the title bar, a bulb hanging at the low point of each span. Bulbs
/// twinkle with a quarter period offset by colour.
fn paint_lights(bounds: Bounds<Pixels>, seconds: f32, window: &mut Window) {
    let width = f32::from(bounds.size.width) - 36.;
    let step = width / BULBS as f32;
    let top = f32::from(bounds.top()) + TITLE_BAR_HEIGHT + 1.;
    let left = f32::from(bounds.left()) + 18.;
    let mut wire = PathBuilder::stroke(px(1.2));
    wire.move_to(point(px(left), px(top)));
    for index in 0..BULBS {
        let start = left + step * index as f32;
        wire.curve_to(
            point(px(start + step), px(top)),
            point(px(start + step / 2.), px(top + WIRE_SAG * 2.)),
        );
    }
    if let Ok(path) = wire.build() {
        window.paint_path(path, hsla(0., 0., 1., 0.28));
    }
    for index in 0..BULBS {
        let delay = (index % 4) as f32 * 0.7;
        let wave = (((seconds - delay) / BULB_PERIOD) * TAU).cos();
        let glow = 0.25 + 0.6 * (1. - wave) / 2.;
        let scale = 0.9 + 0.25 * (1. - wave) / 2.;
        let color = Hsla::from(rgb(BULB_COLORS[index % 4]));
        let center = point(
            px(left + step * (index as f32 + 0.5)),
            px(top + WIRE_SAG + 3.),
        );
        dot(center, 6. * scale, color.opacity(glow * 0.25), window);
        dot(center, 3. * scale, color.opacity(glow), window);
    }
}

#[cfg(test)]
mod tests {
    use super::noise;

    #[test]
    fn noise_stays_in_unit_range_and_is_stable() {
        for index in 0..200 {
            for salt in 0..8 {
                let value = noise(index, salt);
                assert!((0. ..=1.).contains(&value));
                assert_eq!(value, noise(index, salt));
            }
        }
    }
}
