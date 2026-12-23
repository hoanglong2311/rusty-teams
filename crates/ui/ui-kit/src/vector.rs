//! Paints SVG path data as vector paths, so art drawn in an HTML demo moves into the app one to one.

use gpui_kit::*;
use lyon::tessellation::{LineCap, LineJoin, StrokeOptions};

/// A 2D affine transform, as SVG's `matrix(a b c d e f)`: x' = a x + c y + e, y' = b x + d y + f.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

impl Affine {
    pub const IDENTITY: Self = Self {
        a: 1.,
        b: 0.,
        c: 0.,
        d: 1.,
        e: 0.,
        f: 0.,
    };

    pub fn translate(x: f32, y: f32) -> Self {
        Self {
            e: x,
            f: y,
            ..Self::IDENTITY
        }
    }

    pub fn scale(x: f32, y: f32) -> Self {
        Self {
            a: x,
            d: y,
            ..Self::IDENTITY
        }
    }

    pub fn rotate_radians(angle: f32) -> Self {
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
    pub fn rotate(degrees: f32) -> Self {
        Self::rotate_radians(degrees.to_radians())
    }

    pub fn rotate_about(degrees: f32, x: f32, y: f32) -> Self {
        Self::translate(x, y)
            .then(Self::rotate(degrees))
            .then(Self::translate(-x, -y))
    }

    /// This transform applied after `inner`, as nested SVG groups: the outer group is `self`.
    pub fn then(self, inner: Self) -> Self {
        Self {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e,
            f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }

    pub fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    /// How much the transform scales lengths, for stroke widths.
    pub fn length_scale(&self) -> f32 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }
}

/// Paints SVG path data into a window.
pub struct Painter<'a> {
    pub window: &'a mut Window,
    pub alpha: f32,
}

impl Painter<'_> {
    pub fn fill(&mut self, at: Affine, data: &str, color: Background) {
        let mut builder = PathBuilder::fill();
        trace(&mut builder, at, &parse(data));
        self.paint(builder, color);
    }

    pub fn stroke(&mut self, at: Affine, data: &str, width: f32, color: Background) {
        let options = StrokeOptions::default()
            .with_line_width(width * at.length_scale())
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);
        let mut builder = PathBuilder::stroke(px(1.)).with_style(PathStyle::Stroke(options));
        trace(&mut builder, at, &parse(data));
        self.paint(builder, color);
    }

    pub fn ellipse(
        &mut self,
        at: Affine,
        center: (f32, f32),
        radii: (f32, f32),
        color: Background,
    ) {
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

    pub fn rect(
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
    use super::{Affine, Segment, parse};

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
}
