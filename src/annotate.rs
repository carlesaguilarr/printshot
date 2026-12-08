use windows_sys::Win32::Graphics::Gdi::GdiFlush;
use windows_sys::Win32::Graphics::GdiPlus::{PointF, RectF};

use crate::gdi::MemBitmap;
use crate::gdip::Graphics;
use crate::geom::{Point, Rect};
use crate::image::Image;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub const fn to_argb(self, alpha: u8) -> u32 {
        ((alpha as u32) << 24) | ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }

    pub const fn luminance(self) -> u32 {
        (299 * (self.r as u32) + 587 * (self.g as u32) + 114 * (self.b as u32)) / 1000
    }
}

pub const PALETTE: [Color; 7] = [
    Color::new(0xE5, 0x39, 0x35), // Rojo
    Color::new(0xFB, 0x8C, 0x00), // Naranja
    Color::new(0xFD, 0xD8, 0x35), // Amarillo
    Color::new(0x43, 0xA0, 0x47), // Verde
    Color::new(0x1E, 0x88, 0xE5), // Azul
    Color::new(0xFF, 0xFF, 0xFF), // Blanco
    Color::new(0x1E, 0x1E, 0x1E), // Negro
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    None,
    Rect,
    Ellipse,
    Arrow,
    Line,
    Freehand,
    Highlighter,
    Step,
    Text,
    Mosaic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizePreset {
    Small,
    Medium,
    Large,
}

impl SizePreset {
    pub fn stroke_width(self) -> f32 {
        match self {
            SizePreset::Small => 2.0,
            SizePreset::Medium => 4.0,
            SizePreset::Large => 7.0,
        }
    }

    pub fn step_radius(self) -> i32 {
        match self {
            SizePreset::Small => 12,
            SizePreset::Medium => 16,
            SizePreset::Large => 20,
        }
    }

    pub fn font_size(self) -> f32 {
        match self {
            SizePreset::Small => 16.0,
            SizePreset::Medium => 22.0,
            SizePreset::Large => 30.0,
        }
    }

    pub fn mosaic_block(self) -> i32 {
        match self {
            SizePreset::Small => 8,
            SizePreset::Medium => 12,
            SizePreset::Large => 18,
        }
    }

    pub fn step_up(self) -> Self {
        match self {
            SizePreset::Small => SizePreset::Medium,
            SizePreset::Medium | SizePreset::Large => SizePreset::Large,
        }
    }

    pub fn step_down(self) -> Self {
        match self {
            SizePreset::Small | SizePreset::Medium => SizePreset::Small,
            SizePreset::Large => SizePreset::Medium,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Annotation {
    Rect {
        rect: Rect,
        color: Color,
        width: f32,
    },
    Ellipse {
        rect: Rect,
        color: Color,
        width: f32,
    },
    Arrow {
        start: Point,
        end: Point,
        color: Color,
        width: f32,
    },
    Line {
        start: Point,
        end: Point,
        color: Color,
        width: f32,
    },
    Freehand {
        points: Vec<Point>,
        color: Color,
        width: f32,
    },
    Highlighter {
        points: Vec<Point>,
        color: Color,
        width: f32,
    },
    Step {
        pos: Point,
        target: Option<Point>,
        number: u32,
        color: Color,
        radius: i32,
    },
    Text {
        pos: Point,
        text: String,
        color: Color,
        size: f32,
    },
    Mosaic {
        rect: Rect,
        block: i32,
    },
}

pub fn next_step_number(annotations: &[Annotation]) -> u32 {
    annotations
        .iter()
        .filter_map(|a| match a {
            Annotation::Step { number, .. } => Some(*number),
            _ => None,
        })
        .max()
        .unwrap_or(0)
        + 1
}

/// Builds a tapered 7-point Snipaste-style arrow polygon from `start` to `end`.
pub fn arrow_polygon(start: Point, end: Point, width: f32) -> Option<[PointF; 7]> {
    let dx = (end.x - start.x) as f64;
    let dy = (end.y - start.y) as f64;
    let len = dx.hypot(dy);
    if len < 3.0 {
        return None;
    }
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;

    let tail_hw = (width as f64 * 0.35).max(1.0);
    let neck_hw = (width as f64 * 0.95).max(2.2);
    let head_len = (width as f64 * 4.2).max(12.0).min(len * 0.65);
    let head_hw = (head_len * 0.52).max(neck_hw + 2.5);

    let bx = end.x as f64 - ux * head_len;
    let by = end.y as f64 - uy * head_len;

    let pt = |x: f64, y: f64| PointF {
        X: x as f32,
        Y: y as f32,
    };

    Some([
        pt(start.x as f64 + nx * tail_hw, start.y as f64 + ny * tail_hw),
        pt(bx + nx * neck_hw, by + ny * neck_hw),
        pt(bx + nx * head_hw, by + ny * head_hw),
        pt(end.x as f64, end.y as f64),
        pt(bx - nx * head_hw, by - ny * head_hw),
        pt(bx - nx * neck_hw, by - ny * neck_hw),
        pt(start.x as f64 - nx * tail_hw, start.y as f64 - ny * tail_hw),
    ])
}

/// Applies block-averaging pixelation directly to a top-down 32bpp BGRA buffer.
pub fn apply_mosaic_bgra(buf: &mut [u8], buf_w: i32, buf_h: i32, rect: Rect, block: i32) {
    if buf_w <= 0 || buf_h <= 0 || block <= 1 {
        return;
    }
    let bounds = Rect::new(0, 0, buf_w, buf_h);
    let r = rect.intersect(bounds);
    if r.is_empty() {
        return;
    }
    let stride = (buf_w as usize) * 4;
    let step = block.max(2);

    let mut y = r.t;
    while y < r.b {
        let y_end = (y + step).min(r.b);
        let mut x = r.l;
        while x < r.r {
            let x_end = (x + step).min(r.r);
            let mut sum_b = 0u64;
            let mut sum_g = 0u64;
            let mut sum_r = 0u64;
            let mut count = 0u64;

            for py in y..y_end {
                let row_off = (py as usize) * stride;
                for px in x..x_end {
                    let off = row_off + (px as usize) * 4;
                    if off + 3 < buf.len() {
                        sum_b += buf[off] as u64;
                        sum_g += buf[off + 1] as u64;
                        sum_r += buf[off + 2] as u64;
                        count += 1;
                    }
                }
            }

            if count > 0 {
                let avg_b = (sum_b / count) as u8;
                let avg_g = (sum_g / count) as u8;
                let avg_r = (sum_r / count) as u8;
                for py in y..y_end {
                    let row_off = (py as usize) * stride;
                    for px in x..x_end {
                        let off = row_off + (px as usize) * 4;
                        if off + 3 < buf.len() {
                            buf[off] = avg_b;
                            buf[off + 1] = avg_g;
                            buf[off + 2] = avg_r;
                            buf[off + 3] = 255;
                        }
                    }
                }
            }
            x = x_end;
        }
        y = y_end;
    }
}

fn draw_vector_annotation(gp: &Graphics, ann: &Annotation, offset: Point) {
    let ox = offset.x as f32;
    let oy = offset.y as f32;
    match ann {
        Annotation::Rect { rect, color, width } => {
            let r = rect.offset(offset.x, offset.y);
            gp.draw_rect(
                r.l as f32,
                r.t as f32,
                r.width() as f32,
                r.height() as f32,
                *width,
                color.to_argb(255),
            );
        }
        Annotation::Ellipse { rect, color, width } => {
            let r = rect.offset(offset.x, offset.y);
            gp.draw_ellipse(
                r.l as f32,
                r.t as f32,
                r.width() as f32,
                r.height() as f32,
                *width,
                color.to_argb(255),
            );
        }
        Annotation::Arrow {
            start,
            end,
            color,
            width,
        } => {
            let s = start.offset(offset);
            let e = end.offset(offset);
            if let Some(poly) = arrow_polygon(s, e, *width) {
                gp.fill_polygon(&poly, color.to_argb(255));
            }
        }
        Annotation::Line {
            start,
            end,
            color,
            width,
        } => {
            gp.draw_line(
                start.x as f32 + ox,
                start.y as f32 + oy,
                end.x as f32 + ox,
                end.y as f32 + oy,
                *width,
                color.to_argb(255),
            );
        }
        Annotation::Freehand {
            points,
            color,
            width,
        } => {
            let pts: Vec<PointF> = points
                .iter()
                .map(|p| PointF {
                    X: p.x as f32 + ox,
                    Y: p.y as f32 + oy,
                })
                .collect();
            gp.draw_polyline(&pts, *width, color.to_argb(255));
        }
        Annotation::Highlighter {
            points,
            color,
            width,
        } => {
            let pts: Vec<PointF> = points
                .iter()
                .map(|p| PointF {
                    X: p.x as f32 + ox,
                    Y: p.y as f32 + oy,
                })
                .collect();
            gp.draw_polyline(&pts, (*width) * 5.0, color.to_argb(110));
        }
        Annotation::Step {
            pos,
            target,
            number,
            color,
            radius,
        } => {
            let px = pos.x + offset.x;
            let py = pos.y + offset.y;
            let r = (*radius).max(8) as f32;

            if let Some(tgt) = target {
                let tx = tgt.x + offset.x;
                let ty = tgt.y + offset.y;
                let dx = (tx - px) as f64;
                let dy = (ty - py) as f64;
                let dist = dx.hypot(dy);
                if dist > r as f64 + 4.0 {
                    let sx = px + ((dx / dist) * (r as f64 - 1.0)).round() as i32;
                    let sy = py + ((dy / dist) * (r as f64 - 1.0)).round() as i32;
                    let arrow_w = (r * 0.25).clamp(2.5, 5.0);
                    if let Some(poly) =
                        arrow_polygon(Point::new(sx, sy), Point::new(tx, ty), arrow_w)
                    {
                        gp.fill_polygon(&poly, color.to_argb(255));
                    }
                }
            }

            // Subtle shadow
            gp.fill_ellipse(
                px as f32 - r + 1.0,
                py as f32 - r + 2.0,
                r * 2.0,
                r * 2.0,
                Color::new(0, 0, 0).to_argb(90),
            );
            // Filled badge + white border
            gp.fill_ellipse(
                px as f32 - r,
                py as f32 - r,
                r * 2.0,
                r * 2.0,
                color.to_argb(255),
            );
            gp.draw_ellipse(
                px as f32 - r,
                py as f32 - r,
                r * 2.0,
                r * 2.0,
                2.0,
                0xFFFFFFFF,
            );

            let num_str = number.to_string();
            let text_argb = if color.luminance() > 180 {
                Color::new(25, 25, 28).to_argb(255)
            } else {
                0xFFFFFFFF
            };
            let font_sz = (r * 1.15).max(11.0);
            gp.draw_text_centered(
                RectF {
                    X: px as f32 - r,
                    Y: py as f32 - r,
                    Width: r * 2.0,
                    Height: r * 2.0,
                },
                &num_str,
                font_sz,
                true,
                text_argb,
            );
        }
        Annotation::Text {
            pos,
            text,
            color,
            size,
        } => {
            if !text.is_empty() {
                let x = pos.x as f32 + ox;
                let y = pos.y as f32 + oy;
                let shadow = if color.luminance() < 60 {
                    Color::new(255, 255, 255).to_argb(170)
                } else {
                    Color::new(0, 0, 0).to_argb(180)
                };
                gp.draw_text_top_left(x + 1.0, y + 1.0, text, *size, true, shadow);
                gp.draw_text_top_left(x, y, text, *size, true, color.to_argb(255));
            }
        }
        Annotation::Mosaic { .. } => {}
    }
}

trait PointOffsetExt {
    fn offset(self, d: Point) -> Point;
}

impl PointOffsetExt for Point {
    fn offset(self, d: Point) -> Point {
        Point::new(self.x + d.x, self.y + d.y)
    }
}

/// Renders `annotations` (and optional `draft`) onto `mem` shifted by `offset`, clipped to
/// `clip` (in source coords before `offset`). Properly shuts down `Graphics` before direct
/// BGRA mosaic edits and flushes GDI before reading/writing `mem.bits`.
pub fn render_annotations(
    mem: &mut MemBitmap,
    offset: Point,
    clip: Rect,
    annotations: &[Annotation],
    draft: Option<&Annotation>,
) {
    let mem_bounds = Rect::new(0, 0, mem.w, mem.h);
    let local_clip = clip.offset(offset.x, offset.y).intersect(mem_bounds);
    if local_clip.is_empty() {
        return;
    }

    let mut gp: Option<Graphics> = None;
    for ann in annotations.iter().chain(draft.into_iter()) {
        match ann {
            Annotation::Mosaic { rect, block } => {
                // Must destroy GpGraphics before touching mem.bits directly.
                gp.take();
                let r = rect.offset(offset.x, offset.y).intersect(local_clip);
                if !r.is_empty() && !mem.bits.is_null() {
                    let byte_len = (mem.w.max(0) as usize) * (mem.h.max(0) as usize) * 4;
                    unsafe {
                        GdiFlush();
                        let buf = std::slice::from_raw_parts_mut(mem.bits, byte_len);
                        apply_mosaic_bgra(buf, mem.w, mem.h, r, *block);
                    }
                }
            }
            _ => {
                if gp.is_none() {
                    if let Some(g) = Graphics::from_hdc(mem.dc) {
                        g.set_clip(local_clip);
                        gp = Some(g);
                    }
                }
                if let Some(ref g) = gp {
                    draw_vector_annotation(g, ann, offset);
                }
            }
        }
    }
}

pub fn bake_annotations(base: &Image, sel: Rect, annotations: &[Annotation]) -> Option<Image> {
    let cropped = base.crop(sel.l, sel.t, sel.width(), sel.height())?;
    if annotations.is_empty() {
        return Some(cropped);
    }
    let mut mem = MemBitmap::from_image(&cropped)?;
    render_annotations(&mut mem, Point::new(-sel.l, -sel.t), sel, annotations, None);
    Some(mem.to_image())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_polygon_short_returns_none_and_long_is_valid() {
        assert!(arrow_polygon(Point::new(10, 10), Point::new(11, 11), 4.0).is_none());
        let poly = arrow_polygon(Point::new(10, 20), Point::new(110, 20), 4.0).unwrap();
        // Tip is point index 3
        assert!((poly[3].X - 110.0).abs() < 0.01);
        assert!((poly[3].Y - 20.0).abs() < 0.01);
        // Symmetric wings around Y=20
        assert!((poly[2].Y - 20.0 + (poly[4].Y - 20.0)).abs() < 0.01);
    }

    #[test]
    fn apply_mosaic_averages_blocks() {
        // 4x2 image: left 2x2 is (0,0,0,255), right 2x2 is (200,100,40,255)
        let mut buf = vec![0u8; 4 * 2 * 4];
        for y in 0..2usize {
            for x in 0..4usize {
                let off = (y * 4 + x) * 4;
                if x >= 2 {
                    buf[off] = 40;
                    buf[off + 1] = 100;
                    buf[off + 2] = 200;
                }
                buf[off + 3] = 255;
            }
        }
        apply_mosaic_bgra(&mut buf, 4, 2, Rect::new(0, 0, 4, 2), 4);
        // Average over 4x2 = half (0,0,0) and half (40,100,200) -> (20,50,100)
        assert_eq!(buf[0], 20);
        assert_eq!(buf[1], 50);
        assert_eq!(buf[2], 100);
        assert_eq!(buf[3], 255);
        assert_eq!(buf[(1 * 4 + 3) * 4 + 2], 100);
    }

    #[test]
    fn next_step_number_tracks_max_step() {
        let anns = vec![
            Annotation::Rect {
                rect: Rect::new(0, 0, 10, 10),
                color: PALETTE[0],
                width: 2.0,
            },
            Annotation::Step {
                pos: Point::new(20, 20),
                target: None,
                number: 1,
                color: PALETTE[0],
                radius: 14,
            },
            Annotation::Step {
                pos: Point::new(40, 40),
                target: Some(Point::new(80, 80)),
                number: 3,
                color: PALETTE[0],
                radius: 14,
            },
        ];
        assert_eq!(next_step_number(&[]), 1);
        assert_eq!(next_step_number(&anns), 4);
    }

    #[test]
    fn bake_annotations_modifies_output_pixels() {
        crate::gdip::ensure_started();
        let w = 200u32;
        let h = 150u32;
        let rgba = vec![240u8; (w * h * 4) as usize];
        let base = Image::from_rgba(w, h, &rgba).unwrap();
        let anns = vec![
            Annotation::Rect {
                rect: Rect::new(20, 20, 100, 80),
                color: PALETTE[0],
                width: 4.0,
            },
            Annotation::Step {
                pos: Point::new(140, 70),
                target: Some(Point::new(105, 50)),
                number: 1,
                color: PALETTE[4],
                radius: 16,
            },
            Annotation::Text {
                pos: Point::new(25, 100),
                text: "Paso 1".to_string(),
                color: PALETTE[6],
                size: 18.0,
            },
        ];
        let out = bake_annotations(&base, Rect::new(10, 10, 190, 140), &anns).unwrap();
        assert_eq!(out.width, 180);
        assert_eq!(out.height, 130);
        // Badge center in baked coords is (140-10, 70-10) = (130, 60) -> dark text or blue badge
        let px = out.pixel(130 - 10, 60).unwrap();
        assert_eq!(px, (0x1E, 0x88, 0xE5));
    }
}
