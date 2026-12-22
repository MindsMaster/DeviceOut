use nih_plug_egui::egui::{epaint::Mesh, pos2, vec2, Painter, Rect};

use super::draw::{self, RibbonPoint};

pub(super) const WIDTH: f32 = 760.0;
pub(super) const HEIGHT: f32 = 300.0;
pub(super) const CENTER_Y: f32 = 176.0;

const STEP: f32 = 4.0;
const POINTS: usize = (WIDTH / STEP) as usize + 1;
const SWING: f32 = 58.0;
const QUIET: f32 = 0.03;
const FADE_X: f32 = 129.2;
const HOST_LINES: usize = 16;
const DEVICE_LINES: usize = 38;
const HOST: [f32; 3] = [135.0, 150.0, 189.0];
const DEVICE: [[f32; 3]; 3] = [
    [255.0, 90.0, 54.0],
    [255.0, 138.0, 92.0],
    [255.0, 210.0, 166.0],
];
const GLOW: (f32, f32, f32) = (255.0, 106.0, 61.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Track {
    Host,
    Device,
}

/// 后两个参数为相位时刻和距今秒数
pub(super) type Levels<'a> = dyn Fn(Track, f64, f64) -> f32 + 'a;

#[derive(Debug, Clone, Copy)]
pub(super) struct Wave {
    pub now_s: f64,
    pub latency_ms: f32,
    pub px_per_ms: f32,
    pub lively: f32,
    pub connected: f32,
    pub dip: f32,
}

struct Ribbon<'a> {
    track: Track,
    lag_px: f64,
    lines: usize,
    color: &'a dyn Fn(f32) -> [f32; 3],
    body: f32,
    top: f32,
    swing: f32,
    alpha: f32,
}

impl Wave {
    pub(super) fn paint(&self, painter: &Painter, levels: &Levels<'_>) {
        let bounds = Rect::from_min_size(pos2(0.0, 0.0), vec2(WIDTH, HEIGHT));
        let painter = painter.with_clip_rect(painter.clip_rect().intersect(bounds));
        let ppp = painter.ctx().pixels_per_point();

        let warmth = 0.12 * self.connected * self.lively * self.dip;
        painter.add(draw::ellipse_glow(
            pos2(349.6, CENTER_Y),
            vec2(302.4, 122.4),
            draw::rgba(GLOW.0, GLOW.1, GLOW.2, warmth),
        ));

        let mut mesh = Mesh::default();
        let apart = 1.0 - self.connected;
        self.ribbon(
            &mut mesh,
            ppp,
            levels,
            &Ribbon {
                track: Track::Host,
                lag_px: 0.0,
                lines: HOST_LINES,
                color: &|_| HOST,
                body: 0.26 + 0.16 * apart,
                top: 0.6 + 0.25 * apart,
                swing: self.lively,
                alpha: 1.0,
            },
        );
        if self.connected > 0.004 {
            self.ribbon(
                &mut mesh,
                ppp,
                levels,
                &Ribbon {
                    track: Track::Device,
                    lag_px: f64::from(self.latency_ms * self.px_per_ms),
                    lines: DEVICE_LINES,
                    color: &device_color,
                    body: 0.5,
                    top: 1.0,
                    swing: self.lively * self.dip,
                    alpha: self.connected,
                },
            );
        }
        painter.add(mesh);
    }

    fn ribbon(&self, mesh: &mut Mesh, ppp: f32, levels: &Levels<'_>, r: &Ribbon<'_>) {
        let px_per_s = f64::from(self.px_per_ms) * 1.0e3;
        let columns: [(f32, f64, f32, [f32; 3]); POINTS] = std::array::from_fn(|i| {
            let x = i as f32 * STEP;
            let ago = f64::from(WIDTH - x) / px_per_s;
            let u = self.now_s - ago - r.lag_px / px_per_s;
            let level = levels(r.track, u, ago);
            let swing = level.max(QUIET) * r.swing;
            let edge = (x.min(WIDTH - x) / FADE_X).clamp(0.0, 1.0);
            let bright = 0.12 + 0.88 * (swing / 0.2).clamp(0.0, 1.0).powi(2);
            let color = (r.color)(x).map(|c| c * edge * bright);
            (x, u, swing, color)
        });

        let mut line = Vec::with_capacity(POINTS);
        for k in 0..r.lines {
            let z = k as f32 / (r.lines - 1) as f32;
            let (alpha, width) = if k == 0 {
                (r.top, 1.6)
            } else {
                (r.body * (1.0 - 0.7 * z), 1.0)
            };
            line.clear();
            line.extend(columns.iter().map(|&(x, u, swing, color)| {
                let slow = (13.0 * u + f64::from(1.3 * z)).sin() as f32;
                let fast = (27.0 * u + f64::from(3.1 * z)).sin() as f32;
                let y = CENTER_Y + SWING * swing * (slow * (1.0 - 1.55 * z) + 0.3 * fast);
                RibbonPoint {
                    at: pos2(x, y),
                    color: draw::glow(color, alpha * r.alpha),
                }
            }));
            draw::ribbon(mesh, &line, width, ppp);
        }
    }
}

fn device_color(x: f32) -> [f32; 3] {
    let p = x / (WIDTH / 2.0);
    let i = usize::from(p >= 1.0);
    let t = p - i as f32;
    std::array::from_fn(|c| DEVICE[i][c] + (DEVICE[i + 1][c] - DEVICE[i][c]) * t)
}
