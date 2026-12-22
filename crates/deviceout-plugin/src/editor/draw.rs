use std::sync::Arc;

use nih_plug_egui::egui::{
    self,
    emath::TSTransform,
    epaint::{Mesh, RectShape, Shadow, Vertex, WHITE_UV},
    pos2, vec2, Align2, Color32, CornerRadius, Galley, ImageSource, Painter, Pos2, Rect, Stroke,
    StrokeKind,
};

use super::fonts;

pub(super) const BG: Color32 = Color32::from_rgb(8, 9, 10);
pub(super) const SHEET: Color32 = Color32::from_rgb(16, 17, 19);
pub(super) const FLOAT: Color32 = Color32::from_rgb(23, 24, 27);
pub(super) const TIP: Color32 = Color32::from_rgb(35, 36, 40);
pub(super) const TEXT: Color32 = Color32::from_rgb(247, 248, 248);
pub(super) const TEXT_CONTROL: Color32 = Color32::from_rgb(227, 228, 230);
pub(super) const TEXT_SOFT: Color32 = Color32::from_rgb(208, 214, 224);
pub(super) const TEXT_DIM: Color32 = Color32::from_rgb(138, 143, 152);
pub(super) const ACCENT: Color32 = Color32::from_rgb(255, 154, 107);
pub(super) const SWITCH_ON: Color32 = Color32::from_rgb(255, 122, 74);
pub(super) const PRIMARY: Color32 = Color32::from_rgb(232, 233, 234);
pub(super) const GREEN: Color32 = Color32::from_rgb(76, 195, 138);
pub(super) const AMBER: Color32 = Color32::from_rgb(255, 194, 92);
pub(super) const RED: Color32 = Color32::from_rgb(255, 100, 100);
pub(super) const ORANGE: Color32 = Color32::from_rgb(255, 138, 92);

const LETTER_SPACING: f32 = -0.078;
/// 网页会取整字体上下沿
const BASELINE_LIFT: f32 = 0.2;
const FEATHER_PX: f32 = 1.0;
/// CSS 模糊半径换算成线性过渡
const BLUR_TO_RAMP: f32 = 1.25;

/// 伽马空间预乘 与网页一致
pub(super) fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color32 {
    let c = |v: f32| (v * a).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_premultiplied(c(r), c(g), c(b), c(255.0))
}

pub(super) fn white(a: f32) -> Color32 {
    rgba(255.0, 255.0, 255.0, a)
}

/// alpha 为 0 时 egui_glow 按相加混合
pub(super) fn glow([r, g, b]: [f32; 3], a: f32) -> Color32 {
    let c = |v: f32| (v * a).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_premultiplied(c(r), c(g), c(b), 0)
}

pub(super) fn blend(from: Color32, to: Color32, t: f32) -> Color32 {
    let c = |i: usize| {
        let (a, b) = (f32::from(from[i]), f32::from(to[i]));
        (a + (b - a) * t).round() as u8
    };
    Color32::from_rgba_premultiplied(c(0), c(1), c(2), c(3))
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Type {
    pub size: f32,
    pub medium: bool,
    pub spacing: f32,
}

pub(super) const fn regular(size: f32) -> Type {
    Type {
        size,
        medium: false,
        spacing: LETTER_SPACING,
    }
}

pub(super) const fn medium(size: f32) -> Type {
    Type {
        size,
        medium: true,
        spacing: LETTER_SPACING,
    }
}

impl Type {
    fn format(self, color: Color32, line_height: Option<f32>) -> egui::TextFormat {
        egui::TextFormat {
            font_id: egui::FontId::new(self.size, fonts::family(self.medium)),
            color,
            line_height,
            ..Default::default()
        }
    }
}

pub(super) fn text(ctx: &egui::Context, text: &str, font: Type, color: Color32) -> Arc<Galley> {
    layout(ctx, &[(text, color)], font, f32::INFINITY, 1, None)
}

pub(super) fn elided(
    ctx: &egui::Context,
    spans: &[(&str, Color32)],
    font: Type,
    width: f32,
) -> Arc<Galley> {
    layout(ctx, spans, font, width, 1, None)
}

pub(super) struct Lines {
    pub width: f32,
    pub height: f32,
    pub most: usize,
}

pub(super) fn paragraph(
    ctx: &egui::Context,
    text: &str,
    font: Type,
    color: Color32,
    lines: Lines,
) -> Arc<Galley> {
    layout(
        ctx,
        &[(text, color)],
        font,
        lines.width,
        lines.most,
        Some(lines.height),
    )
}

fn layout(
    ctx: &egui::Context,
    spans: &[(&str, Color32)],
    font: Type,
    width: f32,
    max_rows: usize,
    line_height: Option<f32>,
) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::default();
    for (text, color) in spans {
        job.append(text, 0.0, font.format(*color, line_height));
    }
    job.wrap = egui::text::TextWrapping {
        max_width: width,
        max_rows,
        break_anywhere: max_rows == 1,
        overflow_character: Some('…'),
    };
    settle(ctx, ctx.fonts(|f| f.layout_job(job)), font)
}

/// 还原 epaint 取整的字宽和居中的字形
pub(super) fn settle(ctx: &egui::Context, mut galley: Arc<Galley>, font: Type) -> Arc<Galley> {
    let ppp = ctx.pixels_per_point();
    let snap = |v: f32| (v * ppp).round() / ppp;
    let whole = Arc::make_mut(&mut galley);
    let mut widest = 0.0f32;
    for row in &mut whole.rows {
        let Some(first) = row.glyphs.first() else {
            continue;
        };
        let left = first.pos.x;
        let mut x = left;
        let mut vertex = row.visuals.glyph_vertex_range.start;
        for glyph in &mut row.glyphs {
            let height = (glyph.font_impl_height * ppp).max(1.0);
            let advance = glyph.advance_width * height / height.round();
            let lift = (glyph.font_ascent - glyph.font_impl_ascent)
                + 0.5 * (glyph.line_height + glyph.font_impl_height)
                - glyph.font_height;
            let old = glyph.pos + glyph.uv_rect.offset;
            glyph.pos = pos2(x, glyph.pos.y + lift);
            let new = glyph.pos + glyph.uv_rect.offset;
            if glyph.uv_rect.size != egui::Vec2::ZERO {
                let shift = vec2(snap(new.x) - snap(old.x), snap(new.y) - snap(old.y));
                for v in &mut row.visuals.mesh.vertices[vertex..vertex + 4] {
                    v.pos += shift;
                }
                vertex += 4;
            }
            if glyph.advance_width > 0.0 {
                x += advance + font.spacing;
            }
        }
        row.rect.max.x = x;
        row.visuals.mesh_bounds = row.visuals.mesh.calc_bounds();
        widest = widest.max(x - left);
    }
    whole.rect.max.x = whole.rect.min.x + widest;
    whole.mesh_bounds = whole
        .rows
        .iter()
        .fold(Rect::NOTHING, |all, row| all.union(row.visuals.mesh_bounds));
    galley
}

pub(super) fn width(galley: &Galley) -> f32 {
    galley.rect.width()
}

pub(super) fn put(painter: &Painter, left_center: Pos2, galley: &Arc<Galley>) {
    put_inked(painter, left_center, galley, Color32::PLACEHOLDER);
}

pub(super) fn put_inked(painter: &Painter, left_center: Pos2, galley: &Arc<Galley>, ink: Color32) {
    let top = left_center.y - galley.rect.height() / 2.0 - BASELINE_LIFT;
    painter.galley(pos2(left_center.x, top), Arc::clone(galley), ink);
}

pub(super) fn put_right(painter: &Painter, right_center: Pos2, galley: &Arc<Galley>) {
    let x = right_center.x - width(galley);
    put(painter, pos2(x, right_center.y), galley);
}

pub(super) fn round_rect(painter: &Painter, rect: Rect, radius: f32, fill: Color32) {
    painter.add(
        RectShape::filled(rect, CornerRadius::same(radius as u8), fill).with_round_to_pixels(false),
    );
}

pub(super) fn hairline_inside(painter: &Painter, rect: Rect, radius: f32, color: Color32) {
    outline(painter, rect, radius, color, StrokeKind::Inside);
}

fn outline(painter: &Painter, rect: Rect, radius: f32, color: Color32, kind: StrokeKind) {
    painter.add(
        RectShape::new(
            rect,
            CornerRadius::same(radius as u8),
            Color32::TRANSPARENT,
            Stroke::new(1.0_f32, color),
            kind,
        )
        .with_round_to_pixels(false),
    );
}

pub(super) struct Surface {
    pub radius: f32,
    pub fill: Color32,
    pub edge: f32,
    pub drop: f32,
    pub blur: f32,
    pub shade: f32,
}

pub(super) fn surface(painter: &Painter, rect: Rect, s: &Surface) {
    let shadow = Shadow {
        offset: [0, s.drop as i8],
        blur: (s.blur * BLUR_TO_RAMP) as u8,
        spread: 0,
        color: rgba(0.0, 0.0, 0.0, s.shade),
    };
    painter.add(shadow.as_shape(rect, CornerRadius::same(s.radius as u8)));
    round_rect(painter, rect, s.radius, s.fill);
    outline(painter, rect, s.radius, white(s.edge), StrokeKind::Outside);
}

pub(super) fn icon(
    ui: &egui::Ui,
    source: ImageSource<'static>,
    center: Pos2,
    size: f32,
    tint: Color32,
    turn: f32,
) {
    egui::Image::new(source)
        .tint(tint)
        .rotate(turn, vec2(0.5, 0.5))
        .fit_to_exact_size(vec2(size, size))
        .paint_at(ui, Rect::from_center_size(center, vec2(size, size)));
}

pub(super) fn about(rect: Rect, origin: Align2, scale: f32, shift: f32) -> TSTransform {
    about_point(origin.pos_in_rect(&rect), scale, shift)
}

pub(super) fn about_point(origin: Pos2, scale: f32, shift: f32) -> TSTransform {
    TSTransform::new(origin.to_vec2() * (1.0 - scale) + vec2(0.0, shift), scale)
}

pub(super) struct RibbonPoint {
    pub at: Pos2,
    pub color: Color32,
}

pub(super) fn ribbon(mesh: &mut Mesh, points: &[RibbonPoint], width: f32, ppp: f32) {
    let feather = FEATHER_PX / ppp;
    let core = ((width - feather) / 2.0).max(0.0);
    let edge = (width + feather) / 2.0;
    let gain = (width / feather).min(1.0);
    let base = mesh.vertices.len() as u32;
    for (i, point) in points.iter().enumerate() {
        let before = points[i.saturating_sub(1)].at;
        let after = points[(i + 1).min(points.len() - 1)].at;
        let normal = (after - before).normalized().rot90();
        let color = point.color.gamma_multiply(gain);
        for (offset, color) in [
            (-edge, Color32::TRANSPARENT),
            (-core, color),
            (core, color),
            (edge, Color32::TRANSPARENT),
        ] {
            mesh.vertices.push(Vertex {
                pos: point.at + normal * offset,
                uv: WHITE_UV,
                color,
            });
        }
    }
    for i in 0..points.len().saturating_sub(1) as u32 {
        for lane in 0..3 {
            let a = base + i * 4 + lane;
            mesh.add_triangle(a, a + 1, a + 4);
            mesh.add_triangle(a + 1, a + 4, a + 5);
        }
    }
}

pub(super) fn ellipse_glow(center: Pos2, radius: egui::Vec2, color: Color32) -> Mesh {
    const SIDES: u32 = 96;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for i in 0..SIDES {
        let (sin, cos) = (std::f32::consts::TAU * i as f32 / SIDES as f32).sin_cos();
        let rim = center + vec2(cos * radius.x, sin * radius.y);
        mesh.colored_vertex(rim, Color32::TRANSPARENT);
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % SIDES);
    }
    mesh
}

pub(super) fn fading_line(top: Pos2, bottom_y: f32, width: f32, color: Color32) -> Mesh {
    let mut mesh = Mesh::default();
    for (y, color) in [(top.y, color), (bottom_y, Color32::TRANSPARENT)] {
        mesh.colored_vertex(pos2(top.x - width / 2.0, y), color);
        mesh.colored_vertex(pos2(top.x + width / 2.0, y), color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    mesh
}
