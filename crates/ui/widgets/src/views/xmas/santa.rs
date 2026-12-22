//! Santa on his sleigh behind two reindeer, flying a lap over the window now and then, with a trail of
//! stardust. Drawn as vector paths and posed again every frame: legs bend at the knee, the deer gallop out
//! of step, the reins swing, Santa sways a beat behind the sleigh and waves. Look only, it takes no input.
//!
//! The art lives in a 300 x 100 box with the team flying left. Path data uses SVG syntax so the shapes match
//! the approved HTML demo one to one.

use std::f32::consts::{PI, TAU};

use gpui_kit::*;
use lyon::tessellation::{LineCap, LineJoin, StrokeOptions};

use super::noise;

/// Height of the team on screen. The art is three times as wide.
const SIZE: f32 = 56.;
const ART_WIDTH: f32 = 300.;
const ART_HEIGHT: f32 = 100.;
/// Seconds one lap across the window takes.
const FLIGHT: f32 = 18.;
/// Seconds between two laps.
const REST: f32 = 4.;
const LAP: f32 = FLIGHT + REST;
/// Share of a lap spent fading in and out at its ends.
const FADE: f32 = 0.04;
/// Stardust: sparks a second off the back of the runner, and off the red nose.
const DUST_RATE: f32 = 45.;
const NOSE_RATE: f32 = 21.;
/// The trail was tuned per frame at 60 frames a second.
const STEP: f32 = 60.;
const DUST_LIFE: f32 = 1.7;
/// Below this sideways speed, in pixels a second, the team is turning round and squashes through zero width.
const TURN_SPEED: f32 = 30.;
const MAX_TILT: f32 = 0.26;

/// Whether a lap or its trail is on screen at `seconds`, so the overlay can redraw faster.
pub fn active(seconds: f32) -> bool {
    seconds.rem_euclid(LAP) < FLIGHT + DUST_LIFE
}

/// Paints the team and its trail for `seconds` since the overlay started. `seed` picks the paths of the laps.
pub fn paint(bounds: Bounds<Pixels>, seconds: f32, seed: u32, window: &mut Window) {
    let area = Area {
        left: f32::from(bounds.left()),
        top: f32::from(bounds.top()),
        width: f32::from(bounds.size.width),
        height: f32::from(bounds.size.height),
    };
    paint_dust(&area, seconds, seed, window);
    if let Some(flight) = flight(&area, seconds, seed) {
        let mut painter = Painter {
            window,
            alpha: flight.fade,
        };
        let art = Affine::translate(flight.center.0, flight.center.1)
            .then(Affine::rotate_radians(flight.tilt))
            .then(Affine::scale(flight.mirror * flight.scale, flight.scale))
            .then(Affine::translate(-ART_WIDTH / 2., -ART_HEIGHT / 2.));
        paint_team(&mut painter, art, seconds);
    }
}

struct Area {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Route {
    /// Enters high on the right, dips in a wide arc over the top of the window and climbs out on the left.
    Swoop,
    /// Crosses the middle of the window in long waves.
    Wave,
    /// Circles the window inside its edges, anticlockwise so the top edge runs right to left.
    Orbit,
}

/// A fresh random route for every lap.
fn route(lap: i64, seed: u32) -> Route {
    match (noise(lap as usize, seed) * 3.) as u32 {
        0 => Route::Swoop,
        1 => Route::Wave,
        _ => Route::Orbit,
    }
}

/// Mostly even speed with a slight ease, so the team glides in and out rather than moving like a conveyor.
fn travel(t: f32) -> f32 {
    let ease = if t < 0.5 {
        2. * t * t
    } else {
        1. - (-2. * t + 2.).powi(2) / 2.
    };
    0.15 * ease + 0.85 * t
}

/// Centre of the team at share `t` of the lap, relative to the window.
fn route_at(route: Route, t: f32, width: f32, height: f32) -> (f32, f32) {
    let art = SIZE * ART_WIDTH / ART_HEIGHT;
    let span = width + art * 2.;
    let u = travel(t);
    match route {
        Route::Swoop => (
            width + art - u * span,
            40. + 46. * (PI * u).sin() + 8. * (4. * PI * u).sin(),
        ),
        Route::Wave => (
            width + art - u * span,
            height * 0.4 + (u * PI * 2.6).sin() * height * 0.24,
        ),
        Route::Orbit => {
            let margin = 50.;
            let rx = (width / 2. - margin - SIZE).max(40.);
            let ry = (height / 2. - margin - SIZE * 0.4).max(30.);
            let angle = -PI / 2. - u * TAU;
            (
                width / 2. + angle.cos() * rx,
                height / 2. + angle.sin() * ry,
            )
        }
    }
}

struct Flight {
    center: (f32, f32),
    /// Pixels a second.
    velocity: (f32, f32),
    tilt: f32,
    /// 1 faces left, -1 faces right, in between while turning round.
    mirror: f32,
    scale: f32,
    fade: f32,
}

/// Where the team is at `seconds`, or `None` while it rests between laps.
fn flight(area: &Area, seconds: f32, seed: u32) -> Option<Flight> {
    let lap = (seconds / LAP).floor();
    let local = seconds - lap * LAP;
    if local >= FLIGHT {
        return None;
    }
    let t = local / FLIGHT;
    let route = route(lap as i64, seed);
    let (x, y) = route_at(route, t, area.width, area.height);
    let dt = 0.004;
    let (nx, ny) = route_at(route, (t + dt).min(1.), area.width, area.height);
    let (px_, py_) = route_at(route, (t - dt).max(0.), area.width, area.height);
    let span = ((t + dt).min(1.) - (t - dt).max(0.)) * FLIGHT;
    let velocity = ((nx - px_) / span, (ny - py_) / span);
    // Turning: the art squashes through zero width instead of snapping round, and levels out meanwhile.
    let mirror = -(velocity.0 / TURN_SPEED).clamp(-1., 1.);
    let pitch = velocity
        .1
        .atan2(velocity.0.abs())
        .clamp(-MAX_TILT, MAX_TILT);
    let tilt = pitch * -mirror;
    let fade = (t / FADE).min((1. - t) / FADE).clamp(0., 1.);
    Some(Flight {
        center: (area.left + x, area.top + y),
        velocity,
        tilt,
        mirror,
        scale: SIZE / ART_HEIGHT,
        fade,
    })
}

// ---------------------------------------------------------------------------------------------------------
// Stardust

/// Sparks are not stored: each one is born at a fixed time on the lap and its path is worked out from there.
fn paint_dust(area: &Area, seconds: f32, seed: u32, window: &mut Window) {
    for (rate, salt, speed, size, origin) in [
        (DUST_RATE, 40, 1., 2.2, (270., 80.)),
        (NOSE_RATE, 60, 0.5, 1.6, (16., 24.)),
    ] {
        let first = ((seconds - DUST_LIFE) * rate).ceil().max(0.) as i64;
        let last = (seconds * rate).floor() as i64;
        for index in first..=last {
            let born = index as f32 / rate;
            let Some(flight) = flight(area, born, seed) else {
                continue;
            };
            if flight.fade <= 0.2 {
                continue;
            }
            let index = index as usize;
            let decay = 0.010 + noise(index, salt) * 0.012;
            let frames = (seconds - born) * STEP;
            let life = 1. - frames * decay;
            if life <= 0. {
                continue;
            }
            let art = Affine::translate(flight.center.0, flight.center.1)
                .then(Affine::rotate_radians(flight.tilt))
                .then(Affine::scale(
                    flight.mirror.signum() * flight.scale,
                    flight.scale,
                ))
                .then(Affine::translate(-ART_WIDTH / 2., -ART_HEIGHT / 2.));
            let (x0, y0) = art.apply(origin.0, origin.1);
            // Thrown backwards at about a third of the team's speed, with a little scatter.
            let push = -0.35 * 0.072 * speed;
            let vx = flight.velocity.0 * push + (noise(index, salt + 1) - 0.5) * 0.5;
            let vy = flight.velocity.1 * push - 0.15 * speed + (noise(index, salt + 2) - 0.5) * 0.5;
            let drag: f32 = 0.985;
            let glide = (1. - drag.powf(frames)) / (1. - drag);
            let x = x0 + vx * glide;
            let y = y0 + vy * glide + 0.012 * (frames - glide) / (1. - drag);
            let radius = (0.7 + noise(index, salt + 3) * 1.6) * size * flight.scale;
            let twinkle = noise(index, salt + 4) * TAU + frames * 0.25;
            let alpha = life * (0.55 + 0.45 * twinkle.sin());
            let tint = if noise(index, salt + 5) < 0.2 {
                hsla(208. / 360., 1., 0.9, 1.)
            } else {
                hsla(43. / 360., 1., 0.79, 1.)
            };
            dot(x, y, radius * 4., tint.opacity(alpha * 0.1), window);
            dot(x, y, radius * 2.2, tint.opacity(alpha * 0.22), window);
            let core = hsla(43. / 360., 1., 0.96, alpha);
            if noise(index, salt + 6) < 0.3 {
                star(x, y, radius, twinkle * 0.2, core, window);
            } else {
                dot(x, y, radius * 0.7, core, window);
            }
        }
    }
}

fn dot(x: f32, y: f32, radius: f32, color: Hsla, window: &mut Window) {
    let side = px(radius * 2.);
    window.paint_quad(
        fill(
            Bounds::new(point(px(x - radius), px(y - radius)), size(side, side)),
            color,
        )
        .corner_radii(px(radius)),
    );
}

/// A four pointed sparkle.
fn star(x: f32, y: f32, radius: f32, turn: f32, color: Hsla, window: &mut Window) {
    let mut builder = PathBuilder::fill();
    for arm in 0..8 {
        let angle = turn + arm as f32 * PI / 4.;
        let reach = if arm % 2 == 0 {
            radius * 2.8
        } else {
            radius * 0.7
        };
        let at = point(px(x + angle.sin() * reach), px(y - angle.cos() * reach));
        if arm == 0 {
            builder.move_to(at);
        } else {
            builder.line_to(at);
        }
    }
    builder.close();
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

// ---------------------------------------------------------------------------------------------------------
// The team

const DEER_POS: [(f32, f32); 2] = [(6., 10.), (80., 14.)];
const HIP_Y: f32 = 37.;
const THIGH: f32 = 8.5;
const SHIN: f32 = 9.;
/// Hip x, front pair, phase offset in half turns. Odd entries are the far legs, drawn behind the body.
const LEGS: [(f32, bool, f32); 4] = [
    (28., true, 0.),
    (32., true, 0.35),
    (52., false, 0.15),
    (56., false, 0.5),
];
const COLLAR: (f32, f32) = (30., 30.);
const HAND: (f32, f32) = (183., 50.);
const BLINK: [f32; 2] = [2.6, 3.4];
/// Seconds for one gallop stroke, a swell of the sleigh and one hello.
const STRIDE: f32 = 0.62;
const SWELL: f32 = 1.9;
const WAVE_EVERY: f32 = 4.2;

const COAT_TOP: u32 = 0xe8384f;
const COAT_BOTTOM: u32 = 0xa8182e;
const GOLD: u32 = 0xf2c744;
const MITTEN: u32 = 0x2bac76;
const REIN: u32 = 0xd9a84a;
const WHITE: u32 = 0xffffff;
const DARK: u32 = 0x2a1a12;

fn gradient(top: u32, bottom: u32) -> Background {
    linear_gradient(
        180.,
        linear_color_stop(rgb(top), 0.),
        linear_color_stop(rgb(bottom), 1.),
    )
}

fn fur() -> Background {
    gradient(0xb37b4a, 0x6b3f24)
}

fn coat() -> Background {
    gradient(COAT_TOP, COAT_BOTTOM)
}

fn gold() -> Background {
    linear_gradient(
        135.,
        linear_color_stop(rgb(0xffe28a), 0.),
        linear_color_stop(rgb(0xc98f16), 1.),
    )
}

fn solid(color: u32) -> Background {
    Hsla::from(rgb(color)).into()
}

struct DeerPose {
    body: Affine,
    head: Affine,
    bell: Affine,
    eye: Affine,
    legs: [(Affine, Affine); 4],
    collar: (f32, f32),
}

fn deer_pose(index: usize, t: f32, art: Affine) -> DeerPose {
    let phase = (t / STRIDE + index as f32 * 0.45) * TAU;
    let (base_x, base_y) = DEER_POS[index];
    let y = base_y - phase.sin() * 3.2;
    let tilt = -phase.cos() * 4.;
    let body = art
        .then(Affine::translate(base_x, y))
        .then(Affine::rotate_about(tilt, 42., 30.));
    let blink = BLINK[index];
    let closed = (t + index as f32 * 1.7).rem_euclid(blink + 0.12) > blink;
    let eye = if closed {
        Affine::translate(0., 9.5)
            .then(Affine::scale(1., 0.15))
            .then(Affine::translate(0., -9.5))
    } else {
        Affine::IDENTITY
    };
    let legs = LEGS.map(|(hip, front, offset)| {
        let q = phase + offset * PI;
        // A flying gallop: front legs reach forward and tuck, back legs kick out behind.
        let (thigh, knee) = if front {
            (38. + 30. * q.sin(), -(55. + 35. * q.cos()))
        } else {
            (-38. + 30. * (q + 0.9).sin(), 35. + 30. * (q + 0.9).cos())
        };
        let upper = body
            .then(Affine::translate(hip, HIP_Y))
            .then(Affine::rotate(thigh));
        let lower = upper
            .then(Affine::translate(0., THIGH))
            .then(Affine::rotate(knee));
        (upper, lower)
    });
    let (cx, cy) = rotate_point(COLLAR, (42., 30.), tilt);
    DeerPose {
        body,
        head: body.then(Affine::rotate_about((phase + 1.2).sin() * 5., 30., 22.)),
        bell: body.then(Affine::rotate_about((phase * 2.).sin() * 18., 31., 29.)),
        eye,
        legs,
        collar: (base_x + cx, y + cy),
    }
}

fn paint_deer(painter: &mut Painter, pose: &DeerPose, red_nose: bool, t: f32) {
    let leg = |painter: &mut Painter, index: usize| {
        let far = index % 2 == 1;
        let (upper, lower) = pose.legs[index];
        let (thigh, width, shin) = if far {
            (solid(0x5e371f), 3.2, 0x4f2e1a)
        } else {
            (gradient(0x7a4a2c, 0x5a341e), 3.6, 0x6b3f24)
        };
        painter.stroke(upper, &format!("M0 0 L0 {THIGH}"), width, thigh);
        painter.stroke(lower, &format!("M0 0 L0 {SHIN}"), 2.8, solid(shin));
        painter.stroke(
            lower,
            &format!("M-1.6 {} h3.4", SHIN + 1.),
            2.6,
            solid(DARK),
        );
    };
    let body = pose.body;
    leg(painter, 1);
    leg(painter, 3);
    painter.fill(body, "M60 30c4-3 7-1 7 2s-3 4-6 3", solid(0xf3e6d2));
    painter.fill(
        body,
        "M22 32c0-7 9-11 22-11 11 0 18 4 18 11 0 6-6 9-18 9-14 0-22-3-22-9Z",
        fur(),
    );
    painter.stroke(
        body,
        "M30 37c6 2 18 2 26-1",
        2.4,
        Hsla::from(rgb(0xe9cfa6)).opacity(0.85).into(),
    );
    painter.stroke(
        body,
        "M38 23c5 0 10 1 13 3",
        1.4,
        Hsla::from(rgb(0xc99062)).opacity(0.7).into(),
    );
    painter.fill(body, "M33 27c-6-3-9-8-11-14l7-3c2 5 5 9 10 12Z", fur());

    let head = pose.head;
    painter.stroke(
        head,
        "M26 5c-2-5-1-9 2-12M27 0c3-1 5-3 6-6M24 5c-4-3-5-7-4-10M23 1c-3 0-5-1-6-3",
        1.7,
        solid(0xe7c992),
    );
    painter.stroke(head, "M21 6c-1-4 1-7 3-9", 1.5, solid(0xd4b47c));
    painter.ellipse(
        head.then(Affine::rotate_about(-12., 22., 11.)),
        (22., 11.),
        (8.5, 6.6),
        fur(),
    );
    painter.ellipse(head, (14.5, 14.), (5.6, 4.), solid(0xc49466));
    painter.fill(head, "M28 7l7-4-2 7Z", solid(0x8a5634));
    painter.fill(head, "M29 7l4-2-1 3.6Z", solid(0xe7b9a0));
    let eye = head.then(pose.eye);
    painter.ellipse(eye, (21., 9.5), (1.5, 1.5), solid(0x1d1410));
    painter.ellipse(eye, (20.5, 9.), (0.5, 0.5), solid(WHITE));
    painter.stroke(head, "M12 17c2 1 4 1 5 0", 0.9, solid(0x5a341e));
    if red_nose {
        let glow = 0.55 + 0.45 * (t * 4.4).sin();
        let nose = Hsla::from(rgb(0xff3b4e));
        painter.ellipse(
            head,
            (9.6, 13.6),
            (6.5, 6.5),
            nose.opacity(0.18 * glow).into(),
        );
        painter.ellipse(
            head,
            (9.6, 13.6),
            (4.4, 4.4),
            nose.opacity(0.35 * glow).into(),
        );
        painter.ellipse(head, (9.6, 13.6), (2.7, 2.7), nose.into());
        painter.ellipse(head, (8.8, 12.8), (0.8, 0.8), solid(0xffd0d6));
    } else {
        painter.ellipse(head, (9.8, 13.6), (2.2, 1.8), solid(DARK));
    }

    painter.stroke(body, "M29 21c-1 3 0 6 3 8", 3.2, solid(0xc92a42));
    painter.ellipse(pose.bell, (31., 31.), (2., 2.), solid(GOLD));
    painter.ellipse(pose.bell, (30.4, 30.4), (0.6, 0.6), solid(0xfff6c8));
    leg(painter, 0);
    leg(painter, 2);
}

fn paint_team(painter: &mut Painter, art: Affine, t: f32) {
    let deer = [deer_pose(0, t, art), deer_pose(1, t, art)];

    // The sleigh rides a slower swell, and Santa follows it a beat late, which reads as weight.
    let swell = t / SWELL * TAU;
    let rise = swell.sin() * 2.4;
    let roll = swell.cos() * 2.2;
    let lag = (swell - 0.9).sin();
    let sleigh = art
        .then(Affine::translate(0., rise))
        .then(Affine::rotate_about(roll, 225., 66.));

    // Reins: Santa's hand to the second deer, then on to the lead deer, sagging and swinging a little.
    let (hx, hy) = rotate_point((HAND.0, HAND.1 + lag * 1.2), (225., 66.), roll);
    let hand = (hx, hy + rise);
    let rein = |from: (f32, f32), to: (f32, f32), slack: f32| {
        format!(
            "M{} {} Q{} {} {} {}",
            from.0,
            from.1,
            (from.0 + to.0) / 2.,
            (from.1 + to.1) / 2. + slack,
            to.0,
            to.1
        )
    };
    let second = deer[1].collar;
    painter.stroke(
        art,
        &rein(
            (second.0 - 4., second.1 - 6.),
            deer[0].collar,
            5. + (t * 5.1 + 1.).sin() * 1.5,
        ),
        1.2,
        solid(REIN),
    );
    painter.stroke(
        art,
        &rein(hand, second, 7. + (t * 5.1).sin() * 2.),
        1.3,
        solid(REIN),
    );
    paint_deer(painter, &deer[1], false, t);
    paint_deer(painter, &deer[0], true, t);

    // Sack of presents behind Santa.
    let sack = sleigh.then(Affine::rotate_about((swell - 0.6).sin() * 2., 260., 52.));
    painter.fill(
        sack,
        "M244 52c-6-16 2-30 16-30 13 0 20 12 16 30Z",
        gradient(0x9a6a3a, 0x6a4322),
    );
    painter.stroke(sack, "M250 26c4-3 10-3 14 0", 2., solid(0x4a2c14));
    painter.rect(sack, (251., 15., 11., 11.), 1.5, solid(MITTEN));
    painter.rect(sack, (255.6, 15., 2., 11.), 0., solid(GOLD));
    painter.stroke(
        sack,
        "M256.6 15c-2-3-5-3-5 0m5 0c2-3 5-3 5 0",
        1.4,
        solid(GOLD),
    );
    painter.rect(sack, (263., 12., 10., 13.), 1.5, solid(0x3d8ad1));
    painter.rect(sack, (263., 17.5, 10., 2.), 0., solid(WHITE));

    // Santa.
    let santa = sleigh
        .then(Affine::translate(0., lag * 1.2))
        .then(Affine::rotate_about(-lag * 1.5, 220., 62.));
    painter.fill(santa, "M200 62c-2-16 6-28 20-28s22 12 20 28Z", coat());
    painter.stroke(
        santa,
        "M219 35v27",
        4.,
        Hsla::from(rgb(WHITE)).opacity(0.9).into(),
    );
    painter.rect(santa, (200., 53., 40., 6.), 2., solid(DARK));
    painter.stroke(santa, "M215 52h9v8h-9Z", 2., gold());
    painter.stroke(santa, "M206 44c-8 2-14 4-22 6", 7., coat());
    painter.ellipse(santa, HAND, (4., 4.), solid(MITTEN));

    let head = santa.then(Affine::rotate_about((swell - 1.4).sin() * 3., 220., 32.));
    painter.ellipse(head, (220., 25.), (10., 10.), solid(0xf6cba8));
    let cheek = Hsla::from(rgb(0xff8a8a));
    for x in [213., 227.] {
        painter.ellipse(head, (x, 27.), (3.6, 2.6), cheek.opacity(0.25).into());
        painter.ellipse(head, (x, 27.), (2.2, 1.6), cheek.opacity(0.45).into());
    }
    painter.stroke(
        head,
        "M214 23.5q1.6-1.6 3.2 0M223 23.5q1.6-1.6 3.2 0",
        1.3,
        solid(DARK),
    );
    painter.ellipse(head, (220., 27.), (2.3, 2.3), solid(0xf0a888));
    let beard = head.then(Affine::rotate_about((swell - 1.8).sin() * 3., 220., 30.));
    painter.fill(
        beard,
        "M209 27c-2 6 0 13 5 17 2 3 9 3 12 0 5-4 7-11 5-17-2 3-5 5-11 5s-9-2-11-5Z",
        solid(WHITE),
    );
    painter.ellipse(beard, (211., 35.), (3.4, 3.4), solid(WHITE));
    painter.ellipse(beard, (229., 35.), (3.4, 3.4), solid(WHITE));
    painter.ellipse(beard, (220., 44.), (4., 4.), solid(WHITE));
    painter.fill(
        head,
        "M212 30.5c3-3 6-3 8-1 2-2 5-2 8 1-3 2-6 2-8 0-2 2-5 2-8 0Z",
        solid(0xeef3f8),
    );
    painter.fill(head, "M208 19c2-10 9-15 17-13 4 1 6 4 7 8", coat());
    let pompom = head.then(Affine::rotate_about((swell - 2.2).sin() * 14., 230., 12.));
    painter.stroke(pompom, "M230 12c3 1 5 3 6 7", 5., solid(0xc92a42));
    painter.ellipse(pompom, (236.5, 20.5), (3.6, 3.6), solid(WHITE));
    painter.rect(head, (206., 16., 28., 6.), 3., solid(WHITE));

    // A quick hello every few seconds, resting in between.
    let beat = t.rem_euclid(WAVE_EVERY) / WAVE_EVERY;
    let waving = if beat < 0.45 {
        (beat / 0.45 * PI * 3.).sin()
    } else {
        0.
    };
    let arm = santa.then(Affine::rotate_about(-8. + waving * 22., 234., 47.));
    painter.stroke(arm, "M234 46c6-4 9-10 11-17", 7., coat());
    painter.stroke(arm, "M233 47c2-1 4-1 5 1", 3., solid(WHITE));
    painter.ellipse(arm, (245.5, 27.5), (4.2, 4.2), solid(MITTEN));

    // The sleigh: high back on the right, curled runner at the front.
    painter.fill(
        sleigh,
        "M190 56h66c8 0 12-6 12-14V30c0-4 6-4 6 0v14c0 16-10 26-24 26h-52c-8 0-12-6-8-14Z",
        gradient(0xd8344a, 0x8e1426),
    );
    painter.stroke(sleigh, "M194 60h60c6 0 9-3 10-8", 2.2, gold());
    painter.stroke(sleigh, "M212 64c4-3 8-3 12 0s8 3 12 0", 1.6, gold());
    painter.ellipse(sleigh, (203., 64.), (2., 2.), gold());
    painter.ellipse(sleigh, (246., 64.), (2., 2.), gold());
    painter.stroke(sleigh, "M198 70l-3 9M250 70l3 9", 2.6, gold());
    painter.stroke(sleigh, "M268 80H184c-8 0-12-4-12-9 0-4 3-6 6-6", 3., gold());
    painter.ellipse(sleigh, (178., 65.5), (2.2, 2.2), gold());
}

fn rotate_point(point: (f32, f32), about: (f32, f32), degrees: f32) -> (f32, f32) {
    Affine::rotate_about(degrees, about.0, about.1).apply(point.0, point.1)
}

// ---------------------------------------------------------------------------------------------------------
// Drawing

/// A 2D affine transform, as SVG's `matrix(a b c d e f)`: x' = a x + c y + e, y' = b x + d y + f.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Affine {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

impl Affine {
    const IDENTITY: Self = Self {
        a: 1.,
        b: 0.,
        c: 0.,
        d: 1.,
        e: 0.,
        f: 0.,
    };

    fn translate(x: f32, y: f32) -> Self {
        Self {
            e: x,
            f: y,
            ..Self::IDENTITY
        }
    }

    fn scale(x: f32, y: f32) -> Self {
        Self {
            a: x,
            d: y,
            ..Self::IDENTITY
        }
    }

    fn rotate_radians(angle: f32) -> Self {
        let (sin, cos) = angle.sin_cos();
        Self {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            e: 0.,
            f: 0.,
        }
    }

    /// Clockwise on screen by `degrees`, as SVG's `rotate`.
    fn rotate(degrees: f32) -> Self {
        Self::rotate_radians(degrees.to_radians())
    }

    fn rotate_about(degrees: f32, x: f32, y: f32) -> Self {
        Self::translate(x, y)
            .then(Self::rotate(degrees))
            .then(Self::translate(-x, -y))
    }

    /// This transform applied after `inner`, as nested SVG groups: the outer group is `self`.
    fn then(self, inner: Self) -> Self {
        Self {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e,
            f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }

    fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    /// How much the transform scales lengths, for stroke widths.
    fn length_scale(&self) -> f32 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }
}

struct Painter<'a> {
    window: &'a mut Window,
    alpha: f32,
}

impl Painter<'_> {
    fn fill(&mut self, at: Affine, data: &str, color: Background) {
        let mut builder = PathBuilder::fill();
        trace(&mut builder, at, &parse(data));
        self.paint(builder, color);
    }

    fn stroke(&mut self, at: Affine, data: &str, width: f32, color: Background) {
        let options = StrokeOptions::default()
            .with_line_width(width * at.length_scale())
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);
        let mut builder = PathBuilder::stroke(px(1.)).with_style(PathStyle::Stroke(options));
        trace(&mut builder, at, &parse(data));
        self.paint(builder, color);
    }

    fn ellipse(&mut self, at: Affine, center: (f32, f32), radii: (f32, f32), color: Background) {
        // Four cubic arcs, the usual 0.5523 circle approximation.
        let (cx, cy) = center;
        let (rx, ry) = radii;
        let (kx, ky) = (rx * 0.5523, ry * 0.5523);
        let segments = [
            Segment::Move((cx + rx, cy)),
            Segment::Cubic((cx + rx, cy + ky), (cx + kx, cy + ry), (cx, cy + ry)),
            Segment::Cubic((cx - kx, cy + ry), (cx - rx, cy + ky), (cx - rx, cy)),
            Segment::Cubic((cx - rx, cy - ky), (cx - kx, cy - ry), (cx, cy - ry)),
            Segment::Cubic((cx + kx, cy - ry), (cx + rx, cy - ky), (cx + rx, cy)),
            Segment::Close,
        ];
        let mut builder = PathBuilder::fill();
        trace(&mut builder, at, &segments);
        self.paint(builder, color);
    }

    fn rect(
        &mut self,
        at: Affine,
        (x, y, w, h): (f32, f32, f32, f32),
        radius: f32,
        color: Background,
    ) {
        let r = radius.min(w / 2.).min(h / 2.);
        let k = r * 0.5523;
        let segments = [
            Segment::Move((x + r, y)),
            Segment::Line((x + w - r, y)),
            Segment::Cubic((x + w - r + k, y), (x + w, y + r - k), (x + w, y + r)),
            Segment::Line((x + w, y + h - r)),
            Segment::Cubic(
                (x + w, y + h - r + k),
                (x + w - r + k, y + h),
                (x + w - r, y + h),
            ),
            Segment::Line((x + r, y + h)),
            Segment::Cubic((x + r - k, y + h), (x, y + h - r + k), (x, y + h - r)),
            Segment::Line((x, y + r)),
            Segment::Cubic((x, y + r - k), (x + r - k, y), (x + r, y)),
            Segment::Close,
        ];
        let mut builder = PathBuilder::fill();
        trace(&mut builder, at, &segments);
        self.paint(builder, color);
    }

    fn paint(&mut self, builder: PathBuilder, color: Background) {
        if let Ok(path) = builder.build() {
            self.window.paint_path(path, color.opacity(self.alpha));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Segment {
    Move((f32, f32)),
    Line((f32, f32)),
    Quad((f32, f32), (f32, f32)),
    Cubic((f32, f32), (f32, f32), (f32, f32)),
    Close,
}

fn trace(builder: &mut PathBuilder, at: Affine, segments: &[Segment]) {
    let to = |(x, y): (f32, f32)| {
        let (x, y) = at.apply(x, y);
        point(px(x), px(y))
    };
    for segment in segments {
        match *segment {
            Segment::Move(p) => builder.move_to(to(p)),
            Segment::Line(p) => builder.line_to(to(p)),
            Segment::Quad(c, p) => builder.curve_to(to(p), to(c)),
            Segment::Cubic(c1, c2, p) => builder.cubic_bezier_to(to(p), to(c1), to(c2)),
            Segment::Close => builder.close(),
        }
    }
}

/// Reads SVG path data with the commands the art uses: M L H V C S Q Z, absolute or relative, with
/// repeated arguments. Anything else ends the path.
fn parse(data: &str) -> Vec<Segment> {
    let mut numbers = Numbers::new(data);
    let mut segments = Vec::new();
    let mut current = (0., 0.);
    let mut start = (0., 0.);
    let mut last_control: Option<(f32, f32)> = None;
    let mut command = None;
    loop {
        if let Some(letter) = numbers.command() {
            command = Some(letter);
        }
        let Some(letter) = command else { break };
        let relative = letter.is_ascii_lowercase();
        let base = if relative { current } else { (0., 0.) };
        let pair = |numbers: &mut Numbers| -> Option<(f32, f32)> {
            Some((numbers.next()? + base.0, numbers.next()? + base.1))
        };
        match letter.to_ascii_uppercase() {
            'Z' => {
                segments.push(Segment::Close);
                current = start;
                last_control = None;
                command = None;
                continue;
            }
            'M' => {
                let Some(p) = pair(&mut numbers) else { break };
                segments.push(Segment::Move(p));
                current = p;
                start = p;
                last_control = None;
                // Further pairs after a move are lines.
                command = Some(if relative { 'l' } else { 'L' });
            }
            'L' => {
                let Some(p) = pair(&mut numbers) else { break };
                segments.push(Segment::Line(p));
                current = p;
                last_control = None;
            }
            'H' => {
                let Some(x) = numbers.next() else { break };
                let p = (x + base.0, current.1);
                segments.push(Segment::Line(p));
                current = p;
                last_control = None;
            }
            'V' => {
                let Some(y) = numbers.next() else { break };
                let p = (current.0, y + base.1);
                segments.push(Segment::Line(p));
                current = p;
                last_control = None;
            }
            'C' => {
                let (Some(c1), Some(c2), Some(p)) =
                    (pair(&mut numbers), pair(&mut numbers), pair(&mut numbers))
                else {
                    break;
                };
                segments.push(Segment::Cubic(c1, c2, p));
                current = p;
                last_control = Some(c2);
            }
            'S' => {
                let (Some(c2), Some(p)) = (pair(&mut numbers), pair(&mut numbers)) else {
                    break;
                };
                let c1 = match last_control {
                    Some((x, y)) => (2. * current.0 - x, 2. * current.1 - y),
                    None => current,
                };
                segments.push(Segment::Cubic(c1, c2, p));
                current = p;
                last_control = Some(c2);
            }
            'Q' => {
                let (Some(c), Some(p)) = (pair(&mut numbers), pair(&mut numbers)) else {
                    break;
                };
                segments.push(Segment::Quad(c, p));
                current = p;
                last_control = None;
            }
            _ => break,
        }
        if numbers.at_end() {
            break;
        }
    }
    segments
}

/// Splits SVG path data into command letters and numbers, where "4-3" is two numbers and so is "1.5.5".
struct Numbers<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Numbers<'a> {
    fn new(data: &'a str) -> Self {
        Self {
            bytes: data.as_bytes(),
            at: 0,
        }
    }

    fn skip_separators(&mut self) {
        while self.at < self.bytes.len()
            && matches!(self.bytes[self.at], b' ' | b',' | b'\n' | b'\t')
        {
            self.at += 1;
        }
    }

    fn at_end(&mut self) -> bool {
        self.skip_separators();
        self.at >= self.bytes.len()
    }

    /// The command letter at the cursor, if there is one.
    fn command(&mut self) -> Option<char> {
        self.skip_separators();
        let byte = *self.bytes.get(self.at)?;
        if byte.is_ascii_alphabetic() {
            self.at += 1;
            Some(byte as char)
        } else {
            None
        }
    }

    fn next(&mut self) -> Option<f32> {
        self.skip_separators();
        let begin = self.at;
        let mut seen_dot = false;
        if matches!(self.bytes.get(self.at), Some(b'-' | b'+')) {
            self.at += 1;
        }
        while let Some(&byte) = self.bytes.get(self.at) {
            match byte {
                b'0'..=b'9' => self.at += 1,
                b'.' if !seen_dot => {
                    seen_dot = true;
                    self.at += 1;
                }
                _ => break,
            }
        }
        std::str::from_utf8(&self.bytes[begin..self.at])
            .ok()?
            .parse()
            .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Affine, Area, FLIGHT, LAP, MAX_TILT, Route, Segment, TURN_SPEED, flight, parse, route,
    };

    #[test]
    fn path_data_reads_relative_commands_and_packed_numbers() {
        let segments = parse("M10 10c4-3 7-1 7 2s-3 4-6 3h3.4v.5Z");
        assert_eq!(
            segments,
            vec![
                Segment::Move((10., 10.)),
                Segment::Cubic((14., 7.), (17., 9.), (17., 12.)),
                Segment::Cubic((17., 15.), (14., 16.), (11., 15.)),
                Segment::Line((14.4, 15.)),
                Segment::Line((14.4, 15.5)),
                Segment::Close,
            ]
        );
    }

    #[test]
    fn path_data_repeats_the_last_command() {
        let segments = parse("M0 0l1 1 2 2m5 0L9 9");
        assert_eq!(
            segments,
            vec![
                Segment::Move((0., 0.)),
                Segment::Line((1., 1.)),
                Segment::Line((3., 3.)),
                Segment::Move((8., 3.)),
                Segment::Line((9., 9.)),
            ]
        );
    }

    #[test]
    fn nested_transforms_apply_the_inner_one_first() {
        let outer = Affine::translate(10., 0.);
        let inner = Affine::scale(2., 2.);
        assert_eq!(outer.then(inner).apply(1., 1.), (12., 2.));
        let (x, y) = Affine::rotate_about(90., 1., 0.).apply(2., 0.);
        assert!((x - 1.).abs() < 1e-5 && (y - 1.).abs() < 1e-5);
    }

    #[test]
    fn the_team_faces_where_it_flies_and_rests_between_laps() {
        let area = Area {
            left: 0.,
            top: 0.,
            width: 1200.,
            height: 800.,
        };
        for seed in 0..6 {
            for step in 0..200 {
                let seconds = step as f32 * 0.37;
                match flight(&area, seconds, seed) {
                    Some(flight) => {
                        assert!(seconds.rem_euclid(LAP) < FLIGHT);
                        assert!(flight.tilt.abs() <= MAX_TILT + 1e-4);
                        assert!((-1. ..=1.).contains(&flight.mirror));
                        if flight.velocity.0 < -TURN_SPEED {
                            assert_eq!(flight.mirror, 1.);
                        }
                    }
                    None => assert!(seconds.rem_euclid(LAP) >= FLIGHT),
                }
            }
        }
    }

    #[test]
    fn every_route_comes_up() {
        let routes: Vec<Route> = (0..60).map(|lap| route(lap, 7)).collect();
        for wanted in [Route::Swoop, Route::Wave, Route::Orbit] {
            assert!(routes.contains(&wanted));
        }
    }
}
