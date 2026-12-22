use nih_plug_egui::egui::{
    epaint::{Mesh, Vertex, WHITE_UV},
    pos2, Color32, Painter, Rect, Ui,
};

use deviceout_core::WAVE_BLOCK_S;

use super::draw::{self, white, Type};

const WIDTH: f32 = 760.0;
const HEIGHT: f32 = 300.0;
const CENTER_Y: f32 = 178.0;
const REACH: f32 = 110.0;
const LOUDEST: f32 = 1.6;
const THIN: f32 = 0.5;
const COLUMN_S: f64 = 8.0 / 676.0;
const COLUMNS: usize = WIDTH as usize + 3;
const FLOOR_Y: f32 = 296.0;

const BACK: Color32 = Color32::from_rgb(10, 11, 12);
const PLAYED_CENTER: Color32 = Color32::from_rgb(127, 143, 189);
const PLAYED_EDGE: Color32 = Color32::from_rgb(219, 227, 247);
const GAP: Color32 = Color32::from_rgb(242, 184, 75);
const GAP_TEXT: Color32 = Color32::from_rgb(26, 19, 6);
const GAP_TOP: f32 = 56.0;
const TAG_TOP: f32 = 48.0;

pub(super) type Blocks<'a> = dyn Fn(i64) -> Option<(f32, f32)> + 'a;

pub(super) struct Sound<'a> {
    pub now_s: f64,
    pub heard_s: f64,
    pub host: &'a Blocks<'a>,
    pub device: &'a Blocks<'a>,
    pub gaps: Vec<(f64, f64)>,
}

#[derive(Debug, Clone, Copy, Default)]
struct Reach {
    up: f32,
    down: f32,
}

impl Sound<'_> {
    fn x(&self, at_s: f64) -> f32 {
        WIDTH - ((self.now_s - at_s) / COLUMN_S) as f32
    }

    pub(super) fn paint(&self, ui: &Ui) {
        let painter = ui
            .painter()
            .with_clip_rect(Rect::from_min_max(pos2(0.0, 0.0), pos2(WIDTH, HEIGHT)));
        painter.rect_filled(painter.clip_rect(), 0.0, BACK);
        for y in [CENTER_Y - REACH / 2.0, CENTER_Y, CENTER_Y + REACH / 2.0] {
            line(&painter, y, 0.055);
        }

        let sent = self.columns(self.host, |_| false);
        self.fill(&painter, &sent, WIDTH, |_| white(0.17));
        let played = self.columns(self.device, |at_s| self.in_gap(at_s));
        self.fill(&painter, &played, self.x(self.heard_s), |reach| {
            draw::blend(PLAYED_CENTER, PLAYED_EDGE, (reach / REACH).min(1.0))
        });

        for &(start_s, length_s) in &self.gaps {
            self.gap(ui, &painter, start_s, length_s);
        }
        line(&painter, FLOOR_Y, 0.10);
    }

    fn in_gap(&self, at_s: f64) -> bool {
        self.gaps
            .iter()
            .any(|&(start_s, length_s)| (start_s..start_s + length_s).contains(&at_s))
    }

    /// 时间格固定 整体平移 否则边缘会闪
    fn columns(&self, blocks: &Blocks<'_>, silenced: impl Fn(f64) -> bool) -> Vec<Option<Reach>> {
        let last = (self.now_s / COLUMN_S).floor() as i64;
        let first_block = |column: i64| (column as f64 * COLUMN_S / WAVE_BLOCK_S).floor() as i64;
        (0..COLUMNS as i64)
            .map(|n| (last + n + 2 - COLUMNS as i64).min(last))
            .map(|column| {
                let silent = silenced((column as f64 + 0.5) * COLUMN_S);
                (first_block(column)..first_block(column + 1))
                    .filter_map(blocks)
                    .map(|(low, high)| Reach {
                        up: high.clamp(0.0, LOUDEST) * REACH,
                        down: -low.clamp(-LOUDEST, 0.0) * REACH,
                    })
                    .map(|reach| if silent { Reach::default() } else { reach })
                    .reduce(|a, b| Reach {
                        up: a.up.max(b.up),
                        down: a.down.max(b.down),
                    })
            })
            .collect()
    }

    fn fill(
        &self,
        painter: &Painter,
        columns: &[Option<Reach>],
        right: f32,
        color: impl Fn(f32) -> Color32,
    ) {
        let ppp = painter.ctx().pixels_per_point();
        let offset = 0.5 + (self.now_s / COLUMN_S).fract() as f32;
        let side = |pick: fn(&Reach) -> f32| -> Vec<f32> {
            columns
                .iter()
                .map(|c| c.as_ref().map_or(0.0, |c| pick(c).max(THIN)))
                .collect()
        };
        let (up, down) = (side(|c| c.up), side(|c| c.down));

        let mut mesh = Mesh::default();
        for pixel in 0..(right.clamp(0.0, WIDTH) * ppp).ceil() as usize {
            let (x, next) = (pixel as f32 / ppp, (pixel + 1) as f32 / ppp);
            let (top, bottom) = (
                soft_edge(&up, x + offset, next + offset, ppp),
                soft_edge(&down, x + offset, next + offset, ppp),
            );
            if top.1 == 0.0 && bottom.1 == 0.0 {
                continue;
            }
            let shown = ((right - x) * ppp).min(1.0);
            let ink = |reach: f32| color(reach).gamma_multiply(shown);
            let base = mesh.vertices.len() as u32;
            for (y, color) in [
                (-top.1, Color32::TRANSPARENT),
                (-top.0, ink(top.0)),
                (0.0, ink(0.0)),
                (bottom.0, ink(bottom.0)),
                (bottom.1, Color32::TRANSPARENT),
            ] {
                for x in [x, next] {
                    mesh.vertices.push(Vertex {
                        pos: pos2(x, CENTER_Y + y),
                        uv: WHITE_UV,
                        color,
                    });
                }
            }
            for row in 0..4 {
                let a = base + row * 2;
                mesh.add_triangle(a, a + 1, a + 2);
                mesh.add_triangle(a + 1, a + 2, a + 3);
            }
        }
        painter.add(mesh);
    }

    fn gap(&self, ui: &Ui, painter: &Painter, start_s: f64, length_s: f64) {
        let (left, right) = (self.x(start_s), self.x(start_s + length_s));
        if right < 0.0 || left > WIDTH {
            return;
        }
        let band = Rect::from_min_max(pos2(left, GAP_TOP), pos2(right, FLOOR_Y));
        draw::round_rect(painter, band, 0.0, draw::rgba(242.0, 184.0, 75.0, 0.16));

        const FONT: Type = Type {
            size: 10.5,
            medium: true,
            spacing: 0.0,
        };
        let text = format!("{:.0} ms", length_s * 1.0e3);
        let text = draw::text(ui.ctx(), &text, FONT, GAP_TEXT);
        let half = draw::width(&text) / 2.0 + 6.0;
        let x = band.center().x.clamp(half + 4.0, WIDTH - half - 4.0);
        let tag = Rect::from_min_max(pos2(x - half, TAG_TOP), pos2(x + half, TAG_TOP + 17.0));
        draw::round_rect(painter, tag, 4.0, GAP);
        draw::put(painter, pos2(tag.left() + 6.0, tag.center().y), &text);
    }
}

fn line(painter: &Painter, y: f32, alpha: f32) {
    let line = Rect::from_min_max(pos2(0.0, y), pos2(WIDTH, y + 1.0));
    draw::round_rect(painter, line, 0.0, white(alpha));
}

/// 无多重采样 按列内平均高度抗锯齿
fn soft_edge(heights: &[f32], from: f32, to: f32, ppp: f32) -> (f32, f32) {
    let at = |s: f32| {
        let n = s as usize;
        heights[n] + (heights[n + 1] - heights[n]) * s.fract()
    };
    let (start, end) = (at(from), at(to));
    let peak = from.ceil();
    let (mean, low, high) = if peak < to {
        let middle = heights[peak as usize];
        let area = (start + middle) * (peak - from) + (middle + end) * (to - peak);
        (
            area / 2.0 / (to - from),
            start.min(middle).min(end),
            start.max(middle).max(end),
        )
    } else {
        ((start + end) / 2.0, start.min(end), start.max(end))
    };
    if high == 0.0 {
        return (0.0, 0.0);
    }
    let half = (mean - low).min(high - mean).max(0.5 / ppp).min(mean);
    (mean - half, mean + half)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPIKE: [f32; 6] = [0.5, 0.5, 100.0, 0.5, 0.5, 0.5];

    #[test]
    fn a_spike_keeps_its_ink_wherever_it_falls_between_pixels() {
        for ppp in [1.0, 1.25, 1.5, 2.0] {
            let ink = |shift: f32| -> f32 {
                (0..(3.5 * ppp) as usize)
                    .map(|p| {
                        let (from, to) = (p as f32 / ppp, (p + 1) as f32 / ppp);
                        let (inner, outer) = soft_edge(&SPIKE, from + shift, to + shift, ppp);
                        (inner + outer) / 2.0 / ppp
                    })
                    .sum()
            };
            for shift in [0.1, 0.3, 0.45] {
                assert!((ink(shift) - ink(0.0)).abs() < 1.0, "{ppp} {shift}");
            }
        }
    }

    #[test]
    fn a_column_without_sound_leaves_no_ink() {
        assert_eq!(soft_edge(&[0.0; 4], 0.2, 1.2, 1.0), (0.0, 0.0));
        let (inner, outer) = soft_edge(&[0.5; 4], 0.2, 1.2, 1.0);
        assert_eq!((inner, outer), (0.0, 1.0));
    }
}
