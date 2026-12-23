//! The picture of the Tết page: a goat eats a tear-off calendar, one bite an hour and one sheet a day, so
//! what is left of the calendar is the countdown. Look only: the page puts its buttons on top.
//!
//! The art lives in a 1164 x 752 box, in the woodcut style of Đông Hồ prints.

use std::f32::consts::TAU;
use std::fmt::Write as _;
use std::sync::{Arc, OnceLock};

use chrono::{DateTime, Datelike as _, Timelike as _, Utc, Weekday};
use gpui_kit::*;

use super::DISPLAY_FONT;
use crate::views::vector::{Affine, Painter};

pub const INK: u32 = 0x1f1a17;
pub const PAPER: u32 = 0xfffaf0;
pub const YELLOW: u32 = 0xe9b13b;
pub const RED: u32 = 0xc8371f;
pub const GREEN: u32 = 0x1f5c4d;
const LEAF: u32 = 0x4f8a3c;

const ART_WIDTH: f32 = 1164.;
const ART_HEIGHT: f32 = 752.;
/// The part of the art with the calendar and the goat. The buttons sit right of it.
const POSTER_WIDTH: f32 = 850.;
/// Below these scales the writing on the calendar and beside it gets too small to read.
const SMALLEST_ART: f32 = 0.68;
const SMALLEST_SIDE: f32 = 0.85;
const SIDE_LEFT: f32 = 862.;
const SIDE_TOP: f32 = 58.;
const SIDE_WIDTH: f32 = 262.;
const CORNER: f32 = 10.;

const SHEET: (f32, f32) = (96., 104.);
const SHEET_WIDTH: f32 = 374.;
const SHEET_HEIGHT: f32 = 408.;
/// The column of hours on the right edge of the sheet, which the goat eats.
const HOURS_WIDTH: f32 = 44.;
const HOUR: f32 = SHEET_HEIGHT / 24.;
const GROUND: f32 = 690.;
/// From the goat's mouth down to its hooves.
const LEGS: f32 = 220.;

pub const EAT_SECONDS: f32 = 0.62;
/// The goat shakes its head, bleats, and spits out a paper ball that lands on the fortune slip.
pub const PULL_SECONDS: f32 = 0.95;

/// Pixels of the paper grain, stretched to cover the page.
const GRAIN_SIZE: (u32, u32) = (1160, 750);

const DAY_MS: i64 = 86_400_000;
const HOUR_MS: i64 = 3_600_000;
/// Vietnam has no daylight saving time.
const VIETNAM_MS: i64 = 7 * HOUR_MS;
/// First day on the row of sheets at the bottom, 23 December 2026 in Vietnam.
const ROW_START_MS: i64 = super::TET_MS - 45 * DAY_MS;
const KITCHEN_GODS_MS: i64 = super::TET_MS - 7 * DAY_MS;

/// First days of the lunar months around Tết, in days before it.
const LUNAR_MONTHS: [(i64, &str); 3] = [(0, "Giêng"), (29, "Chạp"), (59, "11")];

fn vietnam_day(ms: i64) -> i64 {
    (ms + VIETNAM_MS).div_euclid(DAY_MS)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Sheets left, today's included.
    Counting(i64),
    /// Seconds left, in the last ten.
    LastSeconds(i64),
    Tet,
}

/// What the calendar shows at one moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub phase: Phase,
    /// Hours of today the goat has eaten.
    bites: usize,
    weekday: &'static str,
    date: String,
    lunar: String,
    today: i64,
}

impl Scene {
    pub fn at(now_ms: i64) -> Self {
        let left = super::TET_MS - now_ms;
        let phase = if left <= 0 {
            Phase::Tet
        } else if left <= 10_000 {
            Phase::LastSeconds((left + 999) / 1_000)
        } else {
            Phase::Counting((left + DAY_MS - 1) / DAY_MS)
        };
        let local = DateTime::<Utc>::from_timestamp_millis(now_ms + VIETNAM_MS).unwrap_or_default();
        let weekday = match local.weekday() {
            Weekday::Mon => "Thứ Hai",
            Weekday::Tue => "Thứ Ba",
            Weekday::Wed => "Thứ Tư",
            Weekday::Thu => "Thứ Năm",
            Weekday::Fri => "Thứ Sáu",
            Weekday::Sat => "Thứ Bảy",
            Weekday::Sun => "Chủ nhật",
        };
        Self {
            phase,
            bites: if phase == Phase::Tet {
                0
            } else {
                local.hour() as usize
            },
            weekday,
            date: local.format("%d/%m/%Y").to_string(),
            lunar: lunar_date(now_ms),
            today: vietnam_day(now_ms) - vietnam_day(ROW_START_MS),
        }
    }

    /// The date on the sheet, for screen readers.
    pub fn spoken_date(&self) -> String {
        format!("{}, {}. {}", self.weekday, self.date, self.lunar)
    }

    /// Where the goat's mouth is: at the lowest bit of the hours it has not eaten yet.
    pub fn goat(&self) -> (f32, f32) {
        let standing = GROUND - LEGS;
        if self.phase == Phase::Tet {
            return (500., standing);
        }
        let bite = SHEET.1 + SHEET_HEIGHT - self.bites as f32 * HOUR + 2.;
        (446., bite.clamp(140., standing))
    }
}

/// Empty before the months the table knows.
fn lunar_date(now_ms: i64) -> String {
    let to_tet = vietnam_day(super::TET_MS) - vietnam_day(now_ms);
    let Some((start, month)) = LUNAR_MONTHS.iter().find(|(start, _)| to_tet <= *start) else {
        return String::new();
    };
    let day = start - to_tet + 1;
    let early = if day <= 10 { "mùng " } else { "" };
    let farewell = if *month == "Chạp" && day == 23 {
        ", tiễn ông Táo"
    } else {
        ""
    };
    format!("Âm lịch: {early}{day} tháng {month}{farewell}")
}

/// Where the art goes on a page of a given size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub scale: f32,
    /// Scale of the buttons and texts beside the picture.
    pub side_scale: f32,
    /// The buttons sit under the picture instead of beside it.
    pub stacked: bool,
    left: f32,
    top: f32,
    width: f32,
    /// Height of the picture, down to the row of sheets.
    pub height: f32,
}

impl Layout {
    pub fn new(width: f32, height: f32) -> Self {
        let mut fit = width / ART_WIDTH;
        if fit < SMALLEST_SIDE {
            // The column stops shrinking, so the picture gives way.
            fit = (width - SIDE_WIDTH * SMALLEST_SIDE) / (ART_WIDTH - SIDE_WIDTH);
        }
        if fit < SMALLEST_ART {
            let scale = (width / POSTER_WIDTH)
                .min((height * 0.8 / ART_HEIGHT).max(SMALLEST_ART))
                .clamp(SMALLEST_ART, 1.);
            return Self {
                scale,
                side_scale: 1.,
                stacked: true,
                left: (width - (POSTER_WIDTH + 40.) * scale) / 2.,
                top: 0.,
                width,
                height: ART_HEIGHT * scale,
            };
        }
        let scale = fit.min(height / ART_HEIGHT).clamp(SMALLEST_ART, 1.35);
        let side_scale = scale.max(SMALLEST_SIDE);
        let used = (ART_WIDTH - SIDE_WIDTH) * scale + SIDE_WIDTH * side_scale;
        let art = ART_HEIGHT * scale;
        // Spare height goes above the calendar, so the ground stays at the foot of the page.
        let height = art.max(height);
        Self {
            scale,
            side_scale,
            stacked: false,
            left: (width - used) / 2.,
            top: (height - art) * 0.6,
            width,
            height,
        }
    }

    fn x(&self, x: f32) -> f32 {
        self.left + x * self.scale
    }

    fn y(&self, y: f32) -> f32 {
        self.top + y * self.scale
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(
            point(px(self.x(x)), px(self.y(y))),
            size(px(w * self.scale), px(h * self.scale)),
        )
    }

    pub fn sheet(&self) -> Bounds<Pixels> {
        self.rect(SHEET.0, SHEET.1, SHEET_WIDTH, SHEET_HEIGHT)
    }

    pub fn beard(&self, goat: (f32, f32)) -> Bounds<Pixels> {
        self.rect(goat.0 + 6., goat.1 + 14., 54., 72.)
    }

    /// The buttons beside the picture.
    pub fn side(&self) -> Bounds<Pixels> {
        let width = SIDE_WIDTH * self.side_scale / self.scale;
        self.rect(SIDE_LEFT, SIDE_TOP, width, 0.)
    }

    fn art(&self, bounds: Bounds<Pixels>) -> Affine {
        Affine::translate(
            f32::from(bounds.left()) + self.left,
            f32::from(bounds.top()) + self.top,
        )
        .then(Affine::scale(self.scale, self.scale))
    }
}

/// What moves on the picture. Only `goat` is set with reduced motion.
#[derive(Clone, Copy, Debug, Default)]
pub struct Motion {
    /// Seconds, drives chewing, tail and ear.
    pub time: f32,
    pub goat: (f32, f32),
    /// Seconds since the beard was pulled.
    pub pull: Option<f32>,
    /// Seconds since the goat took the sheet.
    pub eat: Option<f32>,
}

/// A scrap of paper in the air. Its path is worked out from its age.
#[derive(Clone, Copy, Debug)]
pub struct Scrap {
    pub from: (f32, f32),
    pub drift: f32,
    pub rise: f32,
    pub size: f32,
    pub color: u32,
    pub seconds: f32,
}

pub const CONFETTI: [u32; 4] = [RED, PAPER, GREEN, LEAF];

fn solid(color: u32) -> Background {
    Hsla::from(rgb(color)).into()
}

/// An ink outline around a flat colour, as on a woodcut.
fn cut(painter: &mut Painter, at: Affine, data: &str, color: u32) {
    painter.fill(at, data, solid(color));
    painter.stroke(at, data, 4.5, solid(INK));
}

fn thin(painter: &mut Painter, at: Affine, data: &str) {
    painter.stroke(at, data, 2.6, solid(INK));
}

#[derive(Clone, Copy)]
struct Type {
    size: f32,
    weight: FontWeight,
    display: bool,
    color: u32,
    align: TextAlign,
}

const LABEL: Type = Type {
    size: 11.,
    weight: FontWeight::MEDIUM,
    display: false,
    color: INK,
    align: TextAlign::Center,
};

impl Type {
    fn display(size: f32, color: u32) -> Self {
        Self {
            size,
            weight: FontWeight::NORMAL,
            display: true,
            color,
            ..LABEL
        }
    }
}

/// Writes one line with its baseline at `(x, y)`, no wider than `max` art units.
fn write_line(
    painter: &mut Painter,
    at: Affine,
    text: &str,
    (x, y): (f32, f32),
    max: f32,
    style: Type,
    cx: &mut App,
) {
    let scale = at.length_scale();
    let mut face = painter.window.text_style().font();
    face.weight = style.weight;
    if style.display {
        face.family = DISPLAY_FONT.into();
    }
    let run = TextRun {
        len: text.len(),
        font: face,
        color: Hsla::from(rgb(style.color)).opacity(painter.alpha),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shape = |painter: &Painter, font_size: f32| {
        painter.window.text_system().shape_line(
            text.to_owned().into(),
            px(font_size),
            std::slice::from_ref(&run),
            None,
        )
    };
    let mut line = shape(painter, style.size * scale);
    let room = max * scale;
    if f32::from(line.width()) > room {
        line = shape(painter, style.size * scale * room / f32::from(line.width()));
    }
    let (left, baseline) = at.apply(x, y);
    let left = match style.align {
        TextAlign::Left => px(left),
        TextAlign::Center => px(left) - line.width() / 2.,
        TextAlign::Right => px(left) - line.width(),
    };
    let _ = line.paint(
        point(left, px(baseline) - line.ascent),
        line.ascent + line.descent,
        TextAlign::Left,
        None,
        painter.window,
        cx,
    );
}

/// The calendar, the sun and the ground: everything behind the goat.
pub fn paint_back(
    bounds: Bounds<Pixels>,
    layout: &Layout,
    scene: &Scene,
    motion: &Motion,
    poem: &str,
    window: &mut Window,
    cx: &mut App,
) {
    let at = layout.art(bounds);
    let mut painter = Painter { window, alpha: 1. };
    let painter = &mut painter;
    painter.ellipse(at, (690., 176.), (118., 118.), solid(RED));
    let (grain_width, grain_height) = (px(GRAIN_SIZE.0 as f32), px(GRAIN_SIZE.1 as f32));
    let cover = (bounds.size.width / grain_width).max(bounds.size.height / grain_height);
    let _ = painter.window.paint_image(
        bounds,
        Bounds::new(
            bounds.origin,
            size(grain_width * cover, grain_height * cover),
        ),
        px(CORNER).into(),
        grain(),
        0,
        false,
    );

    thin(painter, at, "M210 62L261 24L312 62");
    painter.ellipse(at, (261., 22.), (7., 7.), solid(INK));
    let sheets_behind = match scene.phase {
        Phase::Counting(days) => (days - 1).clamp(0, 2),
        _ => 0,
    };
    for index in (1..=sheets_behind).rev() {
        let (x, y) = (SHEET.0 + index as f32 * 7., SHEET.1 + index as f32 * 7.);
        let back = format!("M{x} {y}h330v{SHEET_HEIGHT}h-330Z");
        painter.fill(at, &back, solid(0xf1e6cc));
        painter.stroke(at, &back, 2.5, solid(INK));
    }

    let sheet = at.then(Affine::translate(SHEET.0, SHEET.1));
    cut(painter, sheet, &sheet_outline(scene.bites), PAPER);
    paint_sheet_text(painter, sheet, scene, poem, cx);

    if let Some(seconds) = motion.eat {
        // The old sheet, blank, on its way into the mouth. The next one already hangs there.
        let u = (seconds / EAT_SECONDS).clamp(0., 1.);
        let mouth = motion.goat.1 - SHEET.1 - SHEET_HEIGHT * 0.4;
        let (x, y, turn, zoom) = if u < 0.25 {
            let v = u / 0.25;
            (6. * v, -4. * v, 3. * v, 1.)
        } else {
            let v = ((u - 0.25) / 0.75).powi(2);
            (
                mix(6., 24., v),
                mix(-4., mouth, v),
                mix(3., 28., v),
                mix(1., 0.03, v),
            )
        };
        let pivot = (SHEET_WIDTH, SHEET_HEIGHT * 0.4);
        let flying = sheet
            .then(Affine::translate(x + pivot.0, y + pivot.1))
            .then(Affine::rotate(turn))
            .then(Affine::scale(zoom, zoom))
            .then(Affine::translate(-pivot.0, -pivot.1));
        cut(painter, flying, &sheet_outline(scene.bites), PAPER);
    }

    let cover = "M87 56H479Q484 56 484 61V101Q484 106 479 106H87Q82 106 82 101V61Q82 56 87 56Z";
    cut(painter, at, cover, RED);
    write_line(
        painter,
        at,
        "Lịch Đinh Mùi",
        (283., 90.),
        380.,
        Type::display(25., PAPER),
        cx,
    );
}

/// The sheet with one bite out of its right edge for every hour gone, from the bottom up.
fn sheet_outline(bites: usize) -> String {
    let y = SHEET_HEIGHT - bites as f32 * HOUR;
    let mut data = format!("M0 0H{SHEET_WIDTH}V{y}");
    if bites > 0 {
        let _ = write!(data, "L{} {y}", SHEET_WIDTH - HOURS_WIDTH + 6.);
    }
    for bite in 0..bites {
        let depth = 13 + bite * 7 % 9;
        let _ = write!(data, "q-{depth} {} 0 {HOUR}", HOUR / 2.);
    }
    data.push_str("H0Z");
    data
}

fn paint_sheet_text(painter: &mut Painter, at: Affine, scene: &Scene, poem: &str, cx: &mut App) {
    let tet = scene.phase == Phase::Tet;
    let width = if tet {
        SHEET_WIDTH
    } else {
        SHEET_WIDTH - HOURS_WIDTH
    };
    let middle = width / 2.;
    let top = Type {
        size: 13.5,
        weight: FontWeight::BOLD,
        color: RED,
        align: TextAlign::Left,
        ..LABEL
    };
    write_line(painter, at, scene.weekday, (22., 27.), 140., top, cx);
    let right = Type {
        align: TextAlign::Right,
        ..top
    };
    write_line(
        painter,
        at,
        &scene.date,
        (width - 22., 27.),
        140.,
        right,
        cx,
    );

    let (big, unit) = match scene.phase {
        Phase::Counting(days) => (days.to_string(), "tờ nữa là Tết"),
        Phase::LastSeconds(seconds) => (seconds.to_string(), "miếng cuối cùng"),
        Phase::Tet => ("Tết".to_owned(), "Dê ăn hết lịch rồi!"),
    };
    let (size, baseline) = if tet { (128., 160.) } else { (164., 170.) };
    let room = width - 30.;
    write_line(
        painter,
        at,
        &big,
        (middle, baseline),
        room,
        Type::display(size, RED),
        cx,
    );
    write_line(
        painter,
        at,
        unit,
        (middle, 222.),
        room,
        Type::display(22., INK),
        cx,
    );
    let small = Type {
        size: 12.5,
        ..LABEL
    };
    write_line(painter, at, &scene.lunar, (middle, 248.), room, small, cx);
    painter.stroke(at, &format!("M22 260H{}", width - 22.), 2., solid(INK));
    let verse = Type {
        size: 14.5,
        ..LABEL
    };
    for (index, line) in poem.lines().enumerate() {
        let y = 289. + index as f32 * 23.;
        write_line(painter, at, line, (middle, y), room, verse, cx);
    }

    if tet {
        return;
    }
    let left = SHEET_WIDTH - HOURS_WIDTH;
    let end = SHEET_HEIGHT - scene.bites as f32 * HOUR - 6.;
    let mut perforation = String::new();
    let mut y = 6.;
    while y < end {
        let _ = write!(perforation, "M{left} {y}v2");
        y += 8.;
    }
    painter.stroke(at, &perforation, 2., solid(INK));
    for hour in scene.bites..24 {
        let quarter = hour % 6 == 0;
        let style = Type {
            weight: if quarter {
                FontWeight::BOLD
            } else {
                FontWeight::MEDIUM
            },
            color: if quarter { RED } else { INK },
            ..LABEL
        };
        let place = (
            SHEET_WIDTH - HOURS_WIDTH / 2.,
            SHEET_HEIGHT - hour as f32 * HOUR - 4.5,
        );
        write_line(painter, at, &format!("{hour}h"), place, 40., style, cx);
    }
}

/// The goat on its pile of bánh chưng, the ground and the row of sheets.
#[allow(clippy::too_many_arguments)]
pub fn paint_front(
    bounds: Bounds<Pixels>,
    layout: &Layout,
    scene: &Scene,
    motion: &Motion,
    scraps: &[(Scrap, f32)],
    window: &mut Window,
    cx: &mut App,
) {
    let at = layout.art(bounds);
    let mut painter = Painter { window, alpha: 1. };
    let painter = &mut painter;
    let goat = at.then(Affine::translate(motion.goat.0, motion.goat.1));
    paint_pile(painter, goat, motion.goat.1);
    paint_goat(painter, goat, motion);
    paint_ground(painter, bounds, layout);
    if scene.phase != Phase::Tet {
        paint_crumbs(painter, at, 3 + scene.bites / 2);
    }
    paint_row(painter, bounds, layout, scene, cx);
    for (scrap, age) in scraps {
        paint_scrap(painter, at, scrap, *age);
    }
    if let Some(seconds) = motion.pull {
        paint_bleat(painter, goat, seconds, cx);
        paint_ball(painter, at, layout, motion.goat, seconds);
    }
}

fn paint_pile(painter: &mut Painter, at: Affine, mouth: f32) {
    let mut leaves = String::new();
    let mut strings = String::new();
    let mut row = 0;
    while mouth + LEGS + (row * 50) as f32 + 1. < GROUND {
        let y = LEGS + (row * 50) as f32;
        for column in 0..4 {
            let x = (128 + column * 58 + row % 2 * 6) as f32;
            let _ = write!(
                leaves,
                "M{} {y}h48q5 0 5 5v40q0 5-5 5h-48q-5 0-5-5v-40q0-5 5-5Z",
                x + 5.
            );
            let _ = write!(
                strings,
                "M{} {}v46M{} {}v46M{} {}h54M{} {}h54",
                x + 19.,
                y + 2.,
                x + 39.,
                y + 2.,
                x + 2.,
                y + 17.,
                x + 2.,
                y + 34.
            );
        }
        row += 1;
    }
    if row > 0 {
        painter.fill(at, &leaves, solid(LEAF));
        painter.stroke(at, &strings, 3.5, solid(PAPER));
        painter.stroke(at, &leaves, 4.5, solid(INK));
    }
}

/// Runs from 0 to 1 and back once every `period` seconds.
fn swing(time: f32, period: f32) -> f32 {
    0.5 - 0.5 * (time / period * TAU).cos()
}

fn mix(from: f32, to: f32, share: f32) -> f32 {
    from + (to - from) * share
}

/// Straight lines through `(time, value)` points.
fn keyframes(time: f32, frames: &[(f32, f32)]) -> f32 {
    for pair in frames.windows(2) {
        let ((t0, v0), (t1, v1)) = (pair[0], pair[1]);
        if time <= t1 {
            return mix(v0, v1, ((time - t0) / (t1 - t0)).clamp(0., 1.));
        }
    }
    frames.last().map_or(0., |frame| frame.1)
}

fn paint_goat(painter: &mut Painter, at: Affine, motion: &Motion) {
    let time = motion.time;
    let tail = at.then(Affine::rotate_about(16. * swing(time, 1.6), 334., 22.));
    cut(
        painter,
        tail,
        "M330 26C332 6 342-8 358-14C362 2 356 22 342 34Z",
        PAPER,
    );
    for leg in [
        "M198 118L194 214H216L224 124Z",
        "M300 112L306 214H328L330 118Z",
    ] {
        cut(painter, at, leg, 0xe4d9c0);
    }
    painter.fill(at, "M192 202H218V220H190ZM304 202H330V220H303Z", solid(INK));
    cut(
        painter,
        at,
        "M80-44C108-34 122-2 150 6C200-10 284-8 318 14C350 34 354 88 336 124C326 140 306 142 290 132C250 146 \
         206 146 176 136C140 134 108 100 92 62C84 44 70 34 56 26Z",
        PAPER,
    );
    for leg in [
        "M150 118L158 214H180L188 126Z",
        "M270 118L262 214H285L304 122Z",
    ] {
        cut(painter, at, leg, PAPER);
    }
    painter.fill(at, "M157 202H182V220H155ZM261 202H287V220H259Z", solid(INK));
    painter.fill(
        at,
        "M262 62C262 45.4 275.4 32 292 32C308.6 32 322 45.4 322 62C322 88 296 106 270 98Z",
        solid(YELLOW),
    );
    for swirl in [
        "M296 62c0-7-10-8-11 0-1 13 20 14 22-2 2-20-32-24-36 2-3 30 36 40 54 14",
        "M184 58c0-6-9-7-10 0-1 11 18 12 19-2 1-18-28-21-31 2-2 26 32 34 47 12",
    ] {
        painter.stroke(at, swirl, 4., solid(INK));
    }
    thin(
        painter,
        at,
        "M216 24c10 6 22 6 32 0M212 118c10 6 24 6 34 0M132 40c4 10 4 20 0 30",
    );
    cut(
        painter,
        at,
        "M111-14C104 14 92 36 72 42L92 62C112 50 128 24 134 2Z",
        RED,
    );
    painter.ellipse(at, (88., 66.), (14., 14.), solid(INK));
    painter.ellipse(at, (88., 66.), (9.8, 9.8), solid(YELLOW));
    thin(painter, at, "M82 69h12");

    let shake = motion.pull.map_or(0., |seconds| {
        keyframes(
            seconds / 0.7,
            &[(0., 0.), (0.3, -9.), (0.5, 9.), (0.68, -6.), (1., 0.)],
        )
    });
    let (stretch, lean) = motion.pull.map_or((1., 0.), |seconds| {
        let u = seconds / 0.7;
        (
            keyframes(u, &[(0., 1.), (0.3, 1.75), (0.55, 0.8), (1., 1.)]),
            keyframes(u, &[(0., 0.), (0.3, 5.), (0.55, 0.), (1., 0.)]),
        )
    });
    let head = at.then(Affine::rotate_about(shake, 96., 10.));
    cut(
        painter,
        head,
        "M80-46C92-84 122-94 146-78C126-78 112-64 104-38Z",
        0xd8ccb2,
    );
    cut(
        painter,
        head,
        "M58-48C62-92 94-116 130-104C106-98 92-80 86-44Z",
        YELLOW,
    );
    thin(painter, head, "M66-68l18 6M74-84l16 8M88-96l12 11");
    let beard = head
        .then(Affine::translate(36., 22.))
        .then(Affine::scale(1., stretch))
        .then(Affine::rotate(lean))
        .then(Affine::translate(-36., -22.));
    cut(
        painter,
        beard,
        "M22 16C16 38 28 54 16 80C40 68 54 44 54 18Z",
        PAPER,
    );
    thin(painter, beard, "M30 30c0 12 2 20-2 32M41 28c0 10-2 18-6 26");
    let chew = swing(time, 1.);
    let jaw = head
        .then(Affine::rotate_about(-11. * chew, 50., 12.))
        .then(Affine::translate(3. * chew, 0.));
    cut(painter, jaw, "M4 8C6 24 30 32 52 22L50 6Z", PAPER);
    cut(
        painter,
        head,
        "M84-50C60-62 40-54 26-34C14-18-4-12-6 0C-7 12 8 15 24 11C44 18 70 22 86 6C98-10 98-40 84-50Z",
        PAPER,
    );
    painter.fill(
        head,
        "M-5-2C-3-10 8-15 15-19C20-10 18 4 8 12C-2 12-6 8-5-2Z",
        solid(0xf0b7a4),
    );
    thin(painter, head, "M3-3c3-3 6-3 8 0");
    painter.ellipse(head, (50., -27.), (16.2, 14.2), solid(INK));
    painter.ellipse(head, (50., -27.), (11.8, 9.8), solid(0xffffff));
    painter.rect(head, (41., -30.5, 15., 7.), 3.5, solid(INK));
    painter.stroke(head, "M36-44c8-7 18-8 27-3", 4., solid(INK));
    painter.ellipse(
        head,
        (38., -3.),
        (8., 5.),
        Hsla::from(rgb(RED)).opacity(0.75).into(),
    );
    let flick = keyframes(
        (time / 5.).fract(),
        &[(0., 0.), (0.9, 0.), (0.94, -20.), (1., 0.)],
    );
    let ear = head.then(Affine::rotate_about(flick, 84., -32.));
    cut(
        painter,
        ear,
        "M80-36C104-46 126-34 132-14C112-8 90-14 80-36Z",
        PAPER,
    );
}

fn paint_ground(painter: &mut Painter, bounds: Bounds<Pixels>, layout: &Layout) {
    let flat = bounds.top() + px(layout.y(698.));
    painter.window.paint_quad(
        fill(
            Bounds::from_corners(point(bounds.left(), flat), bounds.bottom_right()),
            Hsla::from(rgb(GREEN)),
        )
        .corner_radii(Corners {
            bottom_left: px(CORNER),
            bottom_right: px(CORNER),
            ..Default::default()
        }),
    );
    let at = Affine::translate(
        f32::from(bounds.left()),
        f32::from(bounds.top()) + layout.top,
    )
    .then(Affine::scale(layout.width / ART_WIDTH, layout.scale));
    let ridge = "M0 688C120 676 220 696 360 686S620 676 760 688S1010 696 1164 682";
    painter.fill(at, &format!("{ridge}V700H0Z"), solid(GREEN));
    painter.stroke(at, ridge, 4.5, solid(INK));
}

/// Scraps of the day's hours at the foot of the calendar.
fn paint_crumbs(painter: &mut Painter, at: Affine, count: usize) {
    for index in 0..count {
        let place = at
            .then(Affine::translate(
                (330 + index * 47 % 150) as f32,
                (676 + index * 5 % 9) as f32,
            ))
            .then(Affine::rotate((index * 67) as f32));
        let crumb = "M-7-4L2-7L8 1L1 6L-6 4Z";
        painter.fill(place, crumb, solid(PAPER));
        painter.stroke(place, crumb, 2.5, solid(INK));
    }
}

/// One sheet for each day until Tết along the foot of the picture.
fn paint_row(
    painter: &mut Painter,
    bounds: Bounds<Pixels>,
    layout: &Layout,
    scene: &Scene,
    cx: &mut App,
) {
    let last = vietnam_day(super::TET_MS) - vietnam_day(ROW_START_MS);
    let kitchen_gods = vietnam_day(KITCHEN_GODS_MS) - vietnam_day(ROW_START_MS);
    // As wide as the page, so not in art units sideways.
    let scale = layout.scale;
    let width = layout.width / scale - 52.;
    let at = Affine::translate(
        f32::from(bounds.left()),
        f32::from(bounds.top()) + layout.top,
    )
    .then(Affine::scale(scale, scale))
    .then(Affine::translate(26., 0.));
    let step = (width + 3.) / (last + 1) as f32;
    let label = Type {
        size: 11.5,
        weight: FontWeight::SEMIBOLD,
        color: PAPER,
        align: TextAlign::Right,
        ..LABEL
    };
    for day in 0..=last {
        let x = day as f32 * step;
        let mark = match day {
            _ if day == kitchen_gods => Some("Ông Táo 30/01"),
            _ if day == last => Some("Mùng 1"),
            _ => None,
        };
        let (height, color) = if day < scene.today {
            (7., rgb(PAPER).opacity(0.2))
        } else if day == scene.today {
            (27., rgb(YELLOW).into())
        } else if mark.is_some() {
            (27., rgb(RED).into())
        } else {
            (21., rgb(PAPER).into())
        };
        let (left, top) = at.apply(x, 741. - height);
        painter.window.paint_quad(fill(
            Bounds::new(
                point(px(left), px(top)),
                size(px((step - 3.) * scale), px(height * scale)),
            ),
            color,
        ));
        if let Some(text) = mark {
            write_line(painter, at, text, (x + step - 3., 707.), 200., label, cx);
        } else if day == scene.today && (day - kitchen_gods).abs() > 7 {
            let today = Type {
                align: TextAlign::Left,
                ..label
            };
            write_line(painter, at, "Hôm nay", (x, 707.), 200., today, cx);
        }
    }
}

fn paint_scrap(painter: &mut Painter, at: Affine, scrap: &Scrap, age: f32) {
    let u = (age / scrap.seconds).clamp(0., 1.);
    let (x, y) = if u < 0.4 {
        let v = 1. - (1. - u / 0.4).powi(2);
        (scrap.drift * 0.7 * v, -scrap.rise * v)
    } else {
        let v = (u - 0.4) / 0.6;
        (
            scrap.drift * mix(0.7, 1., v),
            mix(-scrap.rise, GROUND - scrap.from.1, v * v),
        )
    };
    let place = at
        .then(Affine::translate(scrap.from.0 + x, scrap.from.1 + y))
        .then(Affine::rotate(u * 560.));
    let (w, h) = (scrap.size, scrap.size * 0.7);
    painter.fill(
        place,
        &format!("M{} {}h{w}v{h}h-{w}Z", -w / 2., -h / 2.),
        solid(scrap.color),
    );
}

fn paint_bleat(painter: &mut Painter, goat: Affine, seconds: f32, cx: &mut App) {
    painter.alpha = keyframes(
        seconds,
        &[(0., 0.), (0.2, 1.), (0.75, 1.), (PULL_SECONDS, 0.)],
    );
    let place = (240., -46.);
    let ink = Type::display(46., INK);
    for turn in 0..12 {
        let (sin, cos) = (turn as f32 * TAU / 12.).sin_cos();
        let edge = (place.0 + cos * 4.5, place.1 + sin * 4.5);
        write_line(painter, goat, "Beeeee!", edge, 400., ink, cx);
    }
    let paper = Type::display(46., PAPER);
    write_line(painter, goat, "Beeeee!", place, 400., paper, cx);
    painter.alpha = 1.;
}

/// The crumpled fortune, on its way from the mouth to the slip.
fn paint_ball(painter: &mut Painter, at: Affine, layout: &Layout, goat: (f32, f32), seconds: f32) {
    let u = (seconds - 0.33) / (PULL_SECONDS - 0.33);
    if !(0. ..=1.).contains(&u) {
        return;
    }
    let end = if layout.stacked {
        (420., 800.)
    } else {
        // The middle of the slip under the buttons.
        let side = layout.side_scale / layout.scale;
        (SIDE_LEFT + 130. * side, SIDE_TOP + 306. * side)
    };
    let frames =
        |from: f32, middle: f32, to: f32| keyframes(u, &[(0., from), (0.5, middle), (1., to)]);
    let place = at
        .then(Affine::translate(
            frames(goat.0 - 6., goat.0 + 214., end.0),
            frames(goat.1 + 4., (goat.1 - 176.).max(34.), end.1),
        ))
        .then(Affine::rotate(u * 620.))
        .then(Affine::scale(frames(0.4, 0.9, 1.3), frames(0.4, 0.9, 1.3)));
    cut(
        painter,
        place,
        "M-8-14L3-12L14-7L11 6L4 14L-8 12L-14 0Z",
        PAPER,
    );
}

/// The torn paper the fortune is written on.
pub fn paint_slip(bounds: Bounds<Pixels>, window: &mut Window) {
    let at =
        Affine::translate(f32::from(bounds.left()), f32::from(bounds.top())).then(Affine::scale(
            f32::from(bounds.size.width) / 100.,
            f32::from(bounds.size.height) / 100.,
        ));
    Painter { window, alpha: 1. }.fill(
        at,
        "M0 3L8 0L22 3L40 0L58 2L79 0L100 4L98 28L100 55L97 78L100 97L84 100L62 97L41 100L20 98L0 100L2 70L0 40Z",
        solid(PAPER),
    );
}

/// Light specks over the sky, as ink that did not take. Made once.
fn grain() -> Arc<RenderImage> {
    static GRAIN: OnceLock<Arc<RenderImage>> = OnceLock::new();
    GRAIN
        .get_or_init(|| {
            let mut state = 4_u32;
            let mut unit = || {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as f32 / u32::MAX as f32
            };
            let pixels = image::RgbaImage::from_fn(GRAIN_SIZE.0, GRAIN_SIZE.1, |_, _| {
                let noise = (unit() + unit() + unit() + unit()) / 4.;
                let alpha = (2.6 - 5. * noise).clamp(0., 1.) * 0.34;
                // GPUI keeps images as BGRA.
                image::Rgba([0xd1, 0xf5, 0xff, (alpha * 255.) as u8])
            });
            Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]))
        })
        .clone()
}

#[cfg(test)]
mod tests {
    use super::{GROUND, LEGS, Layout, Phase, SHEET, Scene, keyframes, sheet_outline};
    use crate::views::tet_page::parse_ms;

    fn at(time: &str) -> Scene {
        Scene::at(parse_ms(time))
    }

    #[test]
    fn a_sheet_goes_every_vietnamese_midnight() {
        assert_eq!(at("2026-12-23T23:59:59+07:00").phase, Phase::Counting(45));
        assert_eq!(at("2026-12-24T00:00:00+07:00").phase, Phase::Counting(44));
        assert_eq!(at("2027-02-05T12:00:00+07:00").phase, Phase::Counting(1));
        assert_eq!(at("2026-12-23T18:30:00Z").date, "24/12/2026");
    }

    #[test]
    fn the_last_ten_seconds_count_down_to_one() {
        assert_eq!(at("2027-02-05T23:59:49+07:00").phase, Phase::Counting(1));
        assert_eq!(
            at("2027-02-05T23:59:50+07:00").phase,
            Phase::LastSeconds(10)
        );
        assert_eq!(at("2027-02-05T23:59:59+07:00").phase, Phase::LastSeconds(1));
        assert_eq!(at("2027-02-06T00:00:00+07:00").phase, Phase::Tet);
    }

    #[test]
    fn lunar_dates_follow_the_months_around_tet() {
        for (time, lunar) in [
            ("2026-12-09T08:00:00+07:00", "Âm lịch: mùng 1 tháng 11"),
            ("2026-12-23T08:00:00+07:00", "Âm lịch: 15 tháng 11"),
            ("2027-01-08T08:00:00+07:00", "Âm lịch: mùng 1 tháng Chạp"),
            (
                "2027-01-30T08:00:00+07:00",
                "Âm lịch: 23 tháng Chạp, tiễn ông Táo",
            ),
            ("2027-02-05T08:00:00+07:00", "Âm lịch: 29 tháng Chạp"),
            ("2027-02-06T08:00:00+07:00", "Âm lịch: mùng 1 tháng Giêng"),
            ("2027-02-20T08:00:00+07:00", "Âm lịch: 15 tháng Giêng"),
            ("2026-11-01T08:00:00+07:00", ""),
        ] {
            assert_eq!(at(time).lunar, lunar);
        }
        assert_eq!(at("2027-02-06T08:00:00+07:00").weekday, "Thứ Bảy");
    }

    #[test]
    fn the_goat_climbs_during_the_day_and_never_sinks_into_the_ground() {
        let mut last = f32::MAX;
        for hour in 0..24 {
            let scene = at(&format!("2026-12-24T{hour:02}:30:00+07:00"));
            assert_eq!(scene.bites, hour);
            let (_, mouth) = scene.goat();
            assert!(mouth <= last && mouth >= SHEET.1 && mouth + LEGS <= GROUND);
            last = mouth;
        }
        assert_eq!(at("2027-02-06T09:00:00+07:00").goat().1 + LEGS, GROUND);
    }

    #[test]
    fn every_hour_gone_is_one_bite() {
        assert_eq!(sheet_outline(0).matches('q').count(), 0);
        assert_eq!(sheet_outline(23).matches('q').count(), 23);
    }

    #[test]
    fn the_picture_fits_the_page_or_moves_the_buttons_below() {
        for width in [610., 700., 830., 840., 940., 1200., 1900.] {
            for height in [400., 750., 1300.] {
                let layout = Layout::new(width, height);
                assert_eq!(layout.stacked, width < 836.);
                assert!(f32::from(layout.sheet().left()) >= 0.);
                if layout.stacked {
                    assert!(layout.x(446. + 360.) <= width);
                } else {
                    assert!(f32::from(layout.side().right()) <= width);
                    assert!(layout.height >= height);
                }
            }
        }
    }

    #[test]
    fn keyframes_hold_the_ends() {
        let frames = [(0., 1.), (0.5, 3.), (1., 2.)];
        assert_eq!(keyframes(-1., &frames), 1.);
        assert_eq!(keyframes(0.25, &frames), 2.);
        assert_eq!(keyframes(9., &frames), 2.);
    }
}
