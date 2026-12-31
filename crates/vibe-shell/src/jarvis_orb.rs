//! The hologram of Jarvis: a sphere of circuit traces around a bright heart, inside turning rings
//! of data. It is always amber. What Jarvis is doing shows in how it moves, and in words next to it.

use iced::widget::canvas::{self, path, Canvas, Frame, Geometry, Path, Stroke};
use iced::{mouse, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use std::f32::consts::TAU;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrbMode {
    Idle,
    Listening,
    Thinking,
    Building,
    Speaking,
}

/// The one colour of Jarvis, bright enough for text on every surface
pub const AMBER: Color = Color::from_rgb(1.0, 0.71, 0.28);
const EMBER: Color = Color::from_rgb(1.0, 0.47, 0.11);
const GLOW: Color = Color::from_rgb(1.0, 0.91, 0.74);

// The two programs that show the orb each use a part of this
#[allow(dead_code)]
impl OrbMode {
    pub fn from_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "listening" => Self::Listening,
            "thinking" => Self::Thinking,
            "building" => Self::Building,
            "speaking" => Self::Speaking,
            _ => Self::Idle,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Idle => "Ready",
            Self::Listening => "Listening",
            Self::Thinking => "Thinking",
            Self::Building => "Working",
            Self::Speaking => "Speaking",
        }
    }

    /// How fast it moves. The programs let time run at this pace, because turning by
    /// `time x speed` would make it jump whenever the speed changes.
    pub fn pace(&self) -> f32 {
        match self {
            Self::Idle => 0.8,
            Self::Listening => 1.2,
            Self::Thinking => 3.0,
            Self::Building => 2.2,
            Self::Speaking => 1.5,
        }
    }
}

/// Moves the time of the picture on by one frame. `pace` follows the mode without a jolt.
pub fn advance(phase: &mut f32, pace: &mut f32, mode: OrbMode, seconds: f32) {
    *pace += (mode.pace() - *pace) * 0.08;
    *phase += seconds.clamp(0.0, 0.2) * *pace;
    // Far into a day the steps would get coarse
    if *phase > 6000.0 {
        *phase = ASSEMBLED;
    }
}

#[derive(Debug, Clone)]
pub struct JarvisOrb {
    /// Time of the picture, moved on by `advance`. Below `ASSEMBLED` the sphere is still building up.
    pub phase: f32,
    /// How loud the voice is, 0.0 to 1.0
    pub audio_level: f32,
    pub mode: OrbMode,
}

const ASSEMBLED: f32 = 2.2;

impl JarvisOrb {
    pub fn view<'a, Message: 'a>(phase: f32, audio_level: f32, mode: OrbMode, size: f32) -> Element<'a, Message> {
        Canvas::new(Self { phase, audio_level, mode })
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .into()
    }
}

type P3 = [f32; 3];

/// A repeatable "random" number from 0.0 to 1.0, so that the sphere looks the same every time
fn chance(n: usize) -> f32 {
    let mut x = (n as u32).wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995;
    x = (x ^ (x >> 15)).wrapping_mul(0x85eb_ca6b);
    x = (x ^ (x >> 13)).wrapping_mul(0xc2b2_ae35);
    ((x ^ (x >> 16)) & 0xffff) as f32 / 65535.0
}

/// One conductor on the sphere: it follows circles of latitude and longitude with square corners
struct Trace {
    points: Vec<P3>,
    shell: usize,
    seed: f32,
}

fn on_sphere(lat: f32, lon: f32) -> P3 {
    [lat.cos() * lon.cos(), lat.sin(), lat.cos() * lon.sin()]
}

const TRACES: usize = 168;
const SHELLS: [f32; 3] = [1.0, 0.80, 0.60];

fn traces() -> &'static [Trace] {
    static ALL: OnceLock<Vec<Trace>> = OnceLock::new();
    ALL.get_or_init(|| {
        (0..TRACES)
            .map(|i| {
                let c = |k: usize| chance(i * 16 + k);
                // Even over the whole surface: equal steps in height, golden angle around
                let mut lat = (1.0 - 2.0 * (i as f32 + 0.5) / TRACES as f32).asin();
                let mut lon = i as f32 * 2.399_963;
                let mut points = vec![on_sphere(lat, lon)];
                let mut along = c(0) > 0.4;
                for leg in 0..2 + (c(1) * 3.0) as usize {
                    let step = (0.09 + 0.22 * c(2 + leg)) * if c(7 + leg) > 0.5 { 1.0 } else { -1.0 };
                    for _ in 0..3 {
                        if along {
                            lon += step / 3.0 / lat.cos().max(0.3);
                        } else {
                            lat = (lat + step / 3.0).clamp(-1.5, 1.5);
                        }
                        points.push(on_sphere(lat, lon));
                    }
                    along = !along;
                }
                Trace { points, shell: [0, 0, 1, 0, 2, 1][i % 6], seed: c(12) }
            })
            .collect()
    })
}

/// The edges of the solid with twenty faces, which is the heart
fn heart() -> &'static [(P3, P3)] {
    static ALL: OnceLock<Vec<(P3, P3)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let g = 1.618_034_f32;
        let n = (1.0 + g * g).sqrt();
        let mut corners: Vec<P3> = Vec::new();
        for a in [-1.0, 1.0] {
            for b in [-g, g] {
                corners.extend([[0.0, a / n, b / n], [a / n, b / n, 0.0], [b / n, 0.0, a / n]]);
            }
        }
        let far = |p: &P3, q: &P3| ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
        let mut edges = Vec::new();
        for (i, p) in corners.iter().enumerate() {
            for q in &corners[i + 1..] {
                if far(p, q) < 2.1 / n {
                    edges.push((*p, *q));
                }
            }
        }
        edges
    })
}

fn turn(p: P3, yaw: f32, pitch: f32, roll: f32) -> P3 {
    let (s, c) = yaw.sin_cos();
    let p = [p[0] * c + p[2] * s, p[1], p[2] * c - p[0] * s];
    let (s, c) = pitch.sin_cos();
    let p = [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c];
    let (s, c) = roll.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]]
}

/// Collects lines by how near they are, so that a picture needs a handful of strokes, not hundreds
struct Layers([path::Builder; 3]);

impl Layers {
    fn new() -> Self {
        Self([path::Builder::new(), path::Builder::new(), path::Builder::new()])
    }

    fn line(&mut self, a: Point, b: Point, z: f32) {
        let l = &mut self.0[if z < -0.22 { 0 } else if z < 0.35 { 1 } else { 2 }];
        l.move_to(a);
        l.line_to(b);
    }

    fn draw(self, frame: &mut Frame, looks: [(Color, f32, f32); 3]) {
        for (b, (color, a, width)) in self.0.into_iter().zip(looks) {
            frame.stroke(
                &b.build(),
                Stroke::default().with_color(Color { a, ..color }).with_width(width),
            );
        }
    }
}

impl<Message> canvas::Program<Message> for JarvisOrb {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let finite = [bounds.x, bounds.y, bounds.width, bounds.height].iter().all(|v| v.is_finite());
        if !finite || bounds.width <= 1.0 || bounds.height <= 1.0 {
            return Vec::new();
        }
        // Iced 0.13's software renderer cuts a drawing off as if it began in the corner of the window.
        // A frame that reaches from there to the end of the orb keeps all of it.
        let mut frame = Frame::new(renderer, Size::new(bounds.x + bounds.width, bounds.y + bounds.height));
        self.paint(&mut frame, Point::new(bounds.width / 2.0, bounds.height / 2.0), bounds.width.min(bounds.height) / 2.0);
        vec![frame.into_geometry()]
    }
}

impl JarvisOrb {
    fn paint(&self, frame: &mut Frame, center: Point, half: f32) {
        let t = if self.phase.is_finite() { self.phase.max(0.0) } else { 0.0 };
        let level = if self.audio_level.is_finite() { self.audio_level.clamp(0.0, 1.0) } else { 0.0 };
        let voice = match self.mode {
            OrbMode::Listening | OrbMode::Speaking => level,
            _ => 0.0,
        };
        let busy = matches!(self.mode, OrbMode::Thinking | OrbMode::Building);
        let spin = t * 0.26;
        let built = (t / ASSEMBLED).clamp(0.0, 1.0);
        let built = 1.0 - (1.0 - built).powi(3);
        let small = half < 85.0;
        let line = (half / 105.0).clamp(0.75, 1.9);
        let r = half * 0.60;
        let at = |p: P3, r: f32| {
            let near = r / (1.0 - p[2] * 0.16);
            Point::new(center.x + p[0] * near, center.y + p[1] * near)
        };

        // The light it gives off
        let breath = 1.0 + 0.03 * (t * 1.3).sin();
        let light = (0.021 + voice * 0.021 + if busy { 0.007 } else { 0.0 }) * built;
        // Few layers: without a graphics card these areas cost the most
        for i in 0..10 {
            let share = 1.0 - i as f32 / 10.0;
            frame.fill(&Path::circle(center, half * 0.98 * share * breath), Color { a: light, ..EMBER });
        }

        // The scale around it
        let (mut fine, mut strong) = (path::Builder::new(), path::Builder::new());
        let marks = if small { 48 } else { 96 };
        for i in 0..marks {
            let share = i as f32 / marks as f32;
            if share > built {
                break;
            }
            let a = share * TAU - TAU / 4.0;
            let long = i % (marks / 12) == 0;
            let (from, to) = (half * if long { 0.935 } else { 0.955 }, half * 0.975);
            let b = if long { &mut strong } else { &mut fine };
            b.move_to(Point::new(center.x + a.cos() * from, center.y + a.sin() * from));
            b.line_to(Point::new(center.x + a.cos() * to, center.y + a.sin() * to));
        }
        let mut arcs = path::Builder::new();
        for (i, span) in [0.95_f32, 0.34, 0.62].into_iter().enumerate() {
            let from = i as f32 * TAU / 3.0 + spin * 0.8;
            curve(&mut arcs, center, half * 0.915, from, span * built);
        }
        frame.stroke(&fine.build(), Stroke::default().with_color(Color { a: 0.30, ..AMBER }).with_width(line * 0.8));
        frame.stroke(&strong.build(), Stroke::default().with_color(Color { a: 0.75, ..AMBER }).with_width(line));
        frame.stroke(&arcs.build(), Stroke::default().with_color(Color { a: 0.55, ..AMBER }).with_width(line * 1.5));

        // Rings of data, like the platters of a disk: the half behind the sphere is drawn first
        let mut behind = Layers::new();
        let mut before = Layers::new();
        for (n, (radius, pitch, roll, way)) in
            [(1.20_f32, 0.42_f32, -0.34_f32, 1.0_f32), (1.34, 0.30, 0.42, -0.8), (1.42, 1.38, 0.0, 0.45)].into_iter().enumerate()
        {
            let yaw = spin * way * 1.6;
            let steps = if small { 60 } else { 132 };
            let step = TAU / steps as f32;
            let spot = |i: usize, k: f32| {
                let a = i as f32 * step;
                let wave = (a * 6.0 + t * 6.0).sin() * (a * 11.0 - t * 4.5).cos();
                let turned = turn([a.cos(), 0.0, a.sin()], yaw, pitch, roll);
                (at(turned, r * k * (1.0 + voice * 0.12 * wave)), turned[2])
            };
            // Each ring has tracks, and on each track runs of data with gaps between them
            for track in 0..if small { 2 } else { 3 } {
                let k = radius + track as f32 * 0.034;
                let mut i = 0;
                while i < steps {
                    let c = chance(n * 4000 + track * 1000 + i);
                    let run = 1 + (c * c * 9.0) as usize;
                    if chance(n * 4000 + track * 1000 + i + 500) > 0.38 && (i + run) as f32 / steps as f32 <= built {
                        let mut last = spot(i, k);
                        for now in (i + 1..=i + run).map(|i| spot(i, k)) {
                            let layer = if now.1 < 0.0 { &mut behind } else { &mut before };
                            layer.line(last.0, now.0, now.1);
                            last = now;
                        }
                    }
                    i += run + 1;
                }
            }
        }
        behind.draw(frame, [(EMBER, 0.38, line * 0.9), (EMBER, 0.55, line), (AMBER, 0.6, line)]);

        // The sphere
        let mut lines = Layers::new();
        let mut ends = path::Builder::new();
        for (i, trace) in traces().iter().enumerate() {
            // Fewer lines where they would run into each other
            if small && i % 5 > 1 {
                continue;
            }
            let come = ((built * 1.6 - trace.seed * 0.6).clamp(0.0, 1.0)).powi(2);
            if come <= 0.01 {
                continue;
            }
            let away = match self.mode {
                // Pieces leave their place and return, as if it were being rebuilt
                OrbMode::Building => 0.30 * (t * 1.5 + trace.seed * TAU).sin().max(0.0).powi(4),
                OrbMode::Thinking => 0.07 * (t * 3.0 + trace.seed * TAU).sin(),
                _ => 0.0,
            } + (1.0 - come) * 1.1;
            let yaw = spin * [1.0, -1.25, 1.7][trace.shell];
            let place = |p: &P3| {
                let q = turn(*p, yaw, -0.36 + 0.06 * (t * 0.4).sin(), 0.16);
                let ripple = voice * 0.16 * (p[1] * 9.0 - t * 9.0).sin();
                (at(q, r * SHELLS[trace.shell] * (1.0 + away + ripple)), q[2])
            };
            let mut last = place(&trace.points[0]);
            for p in &trace.points[1..] {
                let now = place(p);
                lines.line(last.0, now.0, (last.1 + now.1) / 2.0);
                last = now;
            }
            if last.1 > 0.1 && trace.seed > 0.55 {
                ends.circle(last.0, line * (0.9 + trace.seed));
            }
        }
        lines.draw(frame, [(EMBER, 0.26, line * 0.8), (EMBER, 0.72, line), (AMBER, 0.95, line * 1.25)]);
        frame.fill(&ends.build(), Color { a: 0.95, ..GLOW });

        // The heart
        let beat = 0.5 + 0.5 * (t * 1.7).sin();
        let size = r * (0.25 + 0.03 * beat + voice * 0.12) * built;
        for i in 0..6 {
            let share = 1.9 - i as f32 * 0.24;
            frame.fill(&Path::circle(center, size * share), Color { a: 0.055 + voice * 0.05, ..AMBER });
        }
        let mut core = Layers::new();
        for (p, q) in heart() {
            let (p, q) = (turn(*p, -t * 0.5, 0.5, t * 0.2), turn(*q, -t * 0.5, 0.5, t * 0.2));
            core.line(at(p, size * 1.25), at(q, size * 1.25), (p[2] + q[2]) / 2.0);
        }
        core.draw(frame, [(AMBER, 0.40, line * 0.8), (AMBER, 0.75, line), (GLOW, 0.95, line * 1.1)]);
        frame.fill(&Path::circle(center, size * (0.50 + 0.08 * beat)), Color { a: 0.55, ..AMBER });
        frame.fill(&Path::circle(center, size * 0.36), Color { a: 0.95, ..GLOW });

        before.draw(frame, [(EMBER, 0.6, line), (AMBER, 0.75, line), (GLOW, 0.9, line * 1.15)]);
    }
}

/// Part of a circle as short lines: they can share one path with others
fn curve(b: &mut path::Builder, center: Point, r: f32, from: f32, span: f32) {
    const STEPS: usize = 18;
    for i in 0..=STEPS {
        let a = from + span * i as f32 / STEPS as f32;
        let p = Point::new(center.x + a.cos() * r, center.y + a.sin() * r);
        if i == 0 {
            b.move_to(p);
        } else {
            b.line_to(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sphere_is_round_and_evenly_covered() {
        let all = traces();
        let r = |p: &P3| (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        assert!(all.iter().flat_map(|t| &t.points).all(|p| (r(p) - 1.0).abs() < 0.001));
        for side in 0..3 {
            let up = all.iter().filter(|t| t.points[0][side] > 0.0).count();
            assert!((TRACES * 2 / 5..=TRACES * 3 / 5).contains(&up), "side {side}: {up} of {}", all.len());
        }
        assert_eq!(heart().len(), 30);
        let p = turn([0.6, 0.0, 0.8], 1.0, 2.0, 3.0);
        assert!((r(&p) - 1.0).abs() < 0.001);
    }
}
