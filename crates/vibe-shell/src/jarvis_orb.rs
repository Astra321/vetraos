use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::{mouse, Color, Element, Length, Point, Radians, Rectangle, Renderer, Theme};
use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrbMode {
    Idle,
    Listening,
    Thinking,
    Building,
    Speaking,
}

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
            Self::Idle => "STANDBY",
            Self::Listening => "LISTENING",
            Self::Thinking => "ORCHESTRATING",
            Self::Building => "BUILDING",
            Self::Speaking => "SPEAKING",
        }
    }

    pub fn accent(&self) -> Color {
        match self {
            Self::Idle => Color::from_rgb(0.22, 0.74, 0.97),      // Obsidian Sky Cyan
            Self::Listening => Color::from_rgb(0.20, 0.85, 0.62), // Live Mic Emerald
            Self::Thinking => Color::from_rgb(0.66, 0.50, 0.98),  // Neural Violet
            Self::Building => Color::from_rgb(0.98, 0.74, 0.22),  // Builder Amber Gold
            Self::Speaking => Color::from_rgb(0.36, 0.82, 1.00),  // EdgeTTS Crystal Cyan
        }
    }
}

/// GPU-accelerated 60 FPS J.A.R.V.I.S. Holographic Arc-Reactor & Live Audio Waveform Orb.
#[derive(Debug, Clone)]
pub struct JarvisOrb {
    pub phase: f32,
    pub audio_level: f32, // 0.0..1.0 live PipeWire RMS or speech energy
    pub mode: OrbMode,
}

impl JarvisOrb {
    pub fn view<'a, Message: 'a>(
        phase: f32,
        audio_level: f32,
        mode: OrbMode,
        size: f32,
    ) -> Element<'a, Message> {
        Canvas::new(Self {
            phase,
            audio_level,
            mode,
        })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
    }
}

impl<Message> canvas::Program<Message> for JarvisOrb {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        if !bounds.width.is_finite()
            || !bounds.height.is_finite()
            || bounds.width <= 1.0
            || bounds.height <= 1.0
        {
            return Vec::new();
        }
        let mut frame = Frame::new(renderer, bounds.size());
        let center = frame.center();
        let base_r = (bounds.width.min(bounds.height) * 0.40).max(8.0);
        let accent = self.mode.accent();
        let level = if self.audio_level.is_finite() {
            self.audio_level.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let t = if self.phase.is_finite() { self.phase } else { 0.0 };

        let speed = match self.mode {
            OrbMode::Idle => 0.45,
            OrbMode::Listening => 1.15,
            OrbMode::Thinking => 2.10,
            OrbMode::Building => 1.75,
            OrbMode::Speaking => 1.35,
        };

        let breathe = (t * 2.0).sin() * 0.035 + 1.0;
        let energy = match self.mode {
            OrbMode::Idle => 0.14 + 0.06 * (t * 1.8).sin().abs(),
            OrbMode::Listening => (0.20 + level * 0.85).min(1.0),
            OrbMode::Thinking => 0.45 + 0.20 * (t * 3.8).sin().abs(),
            OrbMode::Building => 0.50 + 0.25 * (t * 4.5).cos().abs(),
            OrbMode::Speaking => {
                let synth = 0.35 + 0.35 * ((t * 7.5).sin() * (t * 3.2).cos()).abs();
                synth.max(level)
            }
        };

        // 1. Soft Ambient Translucent Halos (layered depth)
        for (scale, alpha) in [
            (1.16 * breathe, 0.05 + energy * 0.05),
            (0.92 * breathe, 0.09 + energy * 0.08),
            (0.66 * breathe, 0.14 + energy * 0.12),
        ] {
            frame.fill(
                &Path::circle(center, base_r * scale),
                Color { a: alpha, ..accent },
            );
        }

        // 2. Outer Segmented Telemetry Ring (3 sweeping holographic arcs)
        let outer_r = base_r * 0.96;
        let outer_rot = t * speed;
        for i in 0..3 {
            let a0 = outer_rot + (i as f32) * (TAU / 3.0);
            let span = 1.18 + energy * 0.25;
            let arc = Path::new(|b| {
                b.arc(canvas::path::Arc {
                    center,
                    radius: outer_r,
                    start_angle: Radians(a0),
                    end_angle: Radians(a0 + span),
                });
            });
            frame.stroke(
                &arc,
                Stroke::default()
                    .with_color(Color { a: 0.72, ..accent })
                    .with_width(2.3),
            );
        }

        // 3. Counter-Rotating Precision Ring (6 crisp arc dashes)
        let mid_r = base_r * 0.80;
        let mid_rot = -t * speed * 1.45;
        for i in 0..6 {
            let a0 = mid_rot + (i as f32) * (TAU / 6.0);
            let arc = Path::new(|b| {
                b.arc(canvas::path::Arc {
                    center,
                    radius: mid_r,
                    start_angle: Radians(a0),
                    end_angle: Radians(a0 + 0.56),
                });
            });
            frame.stroke(
                &arc,
                Stroke::default()
                    .with_color(Color {
                        a: 0.42 + energy * 0.35,
                        ..accent
                    })
                    .with_width(1.6),
            );
        }

        // 4. 36 Radial Audio-Reactive Waveform Bars (pulses live with PipeWire Mic & EdgeTTS!)
        let bars = 36usize;
        let inner_wave_r = base_r * 0.52;
        for i in 0..bars {
            let angle = (i as f32 / bars as f32) * TAU + t * 0.22;
            let harmonic = ((i as f32 * 0.65 + t * 5.2).sin() * 0.5 + 0.5)
                * ((i as f32 * 1.3 - t * 3.1).cos() * 0.45 + 0.55);
            let bar_len = base_r * (0.05 + energy * (0.10 + harmonic * 0.24));
            let p0 = Point::new(
                center.x + angle.cos() * inner_wave_r,
                center.y + angle.sin() * inner_wave_r,
            );
            let p1 = Point::new(
                center.x + angle.cos() * (inner_wave_r + bar_len),
                center.y + angle.sin() * (inner_wave_r + bar_len),
            );
            frame.stroke(
                &Path::line(p0, p1),
                Stroke::default()
                    .with_color(Color {
                        a: 0.38 + harmonic * 0.55,
                        ..accent
                    })
                    .with_width(2.0),
            );
        }

        // 5. Inner Obsidian Crystal Core + Orbiting Neural Nodes
        let core_r = base_r * (0.39 + energy * 0.05);
        frame.fill(
            &Path::circle(center, core_r),
            Color::from_rgba(0.03, 0.05, 0.09, 0.90),
        );
        frame.stroke(
            &Path::circle(center, core_r),
            Stroke::default()
                .with_color(Color { a: 0.88, ..accent })
                .with_width(2.2),
        );

        // Glowing nucleus
        frame.fill(
            &Path::circle(center, core_r * (0.36 + energy * 0.22)),
            Color {
                a: 0.82,
                ..accent
            },
        );
        frame.fill(
            &Path::circle(center, core_r * 0.16),
            Color::from_rgba(0.95, 0.98, 1.0, 0.95),
        );

        // 3 Orbiting light nodes along the precision ring
        for i in 0..3 {
            let a = t * speed * 1.9 + (i as f32) * (TAU / 3.0) + PI * 0.25;
            let pt = Point::new(center.x + a.cos() * mid_r, center.y + a.sin() * mid_r);
            frame.fill(
                &Path::circle(pt, 3.0 + energy * 1.8),
                Color::from_rgba(0.95, 0.99, 1.0, 0.92),
            );
        }

        vec![frame.into_geometry()]
    }
}
