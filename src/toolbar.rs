use windows_sys::Win32::Graphics::GdiPlus::{PointF, RectF};

use crate::annotate::{Color, SizePreset, Tool, PALETTE};
use crate::gdi::MemBitmap;
use crate::gdip::Graphics;
use crate::geom::{Point, Rect};

const BTN_SIZE: i32 = 30;
const SUB_BTN_SIZE: i32 = 26;
const BTN_GAP: i32 = 2;
const BAR_PAD: i32 = 6;
const SEP_W: i32 = 9;
const BAR_GAP: i32 = 8;
const SUB_GAP: i32 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarAction {
    Tool(Tool),
    Size(SizePreset),
    Color(usize),
    Undo,
    Redo,
    Pin,
    Save,
    Copy,
    Cancel,
}

#[derive(Debug, Clone, Copy)]
pub struct ToolbarButton {
    pub rect: Rect,
    pub action: ToolbarAction,
    pub tooltip: &'static str,
}

#[derive(Debug, Clone)]
pub struct ToolbarLayout {
    pub main_rect: Rect,
    pub sub_rect: Option<Rect>,
    pub main_seps: Vec<i32>,
    pub sub_sep: Option<i32>,
    pub buttons: Vec<ToolbarButton>,
}

pub struct ToolbarStateView {
    pub active_tool: Tool,
    pub color_idx: usize,
    pub size: SizePreset,
    pub can_undo: bool,
    pub can_redo: bool,
    pub hovered: Option<ToolbarAction>,
}

const TOOL_ITEMS: [(Tool, &'static str); 9] = [
    (Tool::Rect, "Rectángulo (1)"),
    (Tool::Ellipse, "Elipse (2)"),
    (Tool::Arrow, "Flecha (3)"),
    (Tool::Line, "Línea (4)"),
    (Tool::Freehand, "Lápiz (5)"),
    (Tool::Highlighter, "Resaltador (6)"),
    (Tool::Step, "Número (7)"),
    (Tool::Text, "Texto (8)"),
    (Tool::Mosaic, "Pixelar (9)"),
];

impl ToolbarLayout {
    pub fn compute(sel: Rect, bounds: Rect, active_tool: Tool) -> Self {
        let main_w = BAR_PAD * 2
            + 9 * BTN_SIZE
            + 8 * BTN_GAP
            + SEP_W
            + 2 * BTN_SIZE
            + BTN_GAP
            + SEP_W
            + 4 * BTN_SIZE
            + 3 * BTN_GAP;
        let main_h = BAR_PAD * 2 + BTN_SIZE;

        let show_sub = active_tool != Tool::None;
        let sub_w = BAR_PAD * 2
            + 3 * SUB_BTN_SIZE
            + 2 * BTN_GAP
            + SEP_W
            + PALETTE.len() as i32 * SUB_BTN_SIZE
            + (PALETTE.len() as i32 - 1) * BTN_GAP;
        let sub_h = BAR_PAD * 2 + SUB_BTN_SIZE;

        let extra_h = if show_sub { SUB_GAP + sub_h } else { 0 };
        let total_h = main_h + extra_h;

        let main_x = (sel.r - main_w)
            .min(bounds.r - main_w - 4)
            .max(bounds.l + 4);

        // Decide vertical placement: below sel -> above sel -> inside bottom-right of sel.
        enum Place {
            Below,
            Above,
            Inside,
        }
        let place = if sel.b + BAR_GAP + total_h <= bounds.b - 4 {
            Place::Below
        } else if sel.t - BAR_GAP - total_h >= bounds.t + 4 {
            Place::Above
        } else {
            Place::Inside
        };

        let (main_y, sub_y) = match place {
            Place::Below => {
                let my = sel.b + BAR_GAP;
                (my, my + main_h + SUB_GAP)
            }
            Place::Above => {
                let my = sel.t - BAR_GAP - main_h;
                (my, my - SUB_GAP - sub_h)
            }
            Place::Inside => {
                let my = (sel.b - 8 - main_h)
                    .min(bounds.b - 4 - main_h)
                    .max(bounds.t + 4);
                let sy = if my - SUB_GAP - sub_h >= bounds.t + 4 {
                    my - SUB_GAP - sub_h
                } else {
                    (my + main_h + SUB_GAP).min(bounds.b - 4 - sub_h)
                };
                (my, sy)
            }
        };

        let main_rect = Rect::new(main_x, main_y, main_x + main_w, main_y + main_h);
        let mut buttons = Vec::with_capacity(25);
        let mut main_seps = Vec::with_capacity(2);

        let mut x = main_x + BAR_PAD;
        let by = main_y + BAR_PAD;
        for (i, &(tool, tip)) in TOOL_ITEMS.iter().enumerate() {
            buttons.push(ToolbarButton {
                rect: Rect::new(x, by, x + BTN_SIZE, by + BTN_SIZE),
                action: ToolbarAction::Tool(tool),
                tooltip: tip,
            });
            x += BTN_SIZE + if i + 1 < TOOL_ITEMS.len() { BTN_GAP } else { 0 };
        }

        main_seps.push(x + SEP_W / 2);
        x += SEP_W;

        buttons.push(ToolbarButton {
            rect: Rect::new(x, by, x + BTN_SIZE, by + BTN_SIZE),
            action: ToolbarAction::Undo,
            tooltip: "Deshacer (Ctrl+Z)",
        });
        x += BTN_SIZE + BTN_GAP;
        buttons.push(ToolbarButton {
            rect: Rect::new(x, by, x + BTN_SIZE, by + BTN_SIZE),
            action: ToolbarAction::Redo,
            tooltip: "Rehacer (Ctrl+Y)",
        });
        x += BTN_SIZE;

        main_seps.push(x + SEP_W / 2);
        x += SEP_W;

        let tail = [
            (ToolbarAction::Pin, "Fijar en pantalla (F3)"),
            (ToolbarAction::Save, "Guardar PNG (Ctrl+S)"),
            (ToolbarAction::Copy, "Copiar al portapapeles (Ctrl+C)"),
            (ToolbarAction::Cancel, "Cancelar (Esc)"),
        ];
        for (i, &(action, tip)) in tail.iter().enumerate() {
            buttons.push(ToolbarButton {
                rect: Rect::new(x, by, x + BTN_SIZE, by + BTN_SIZE),
                action,
                tooltip: tip,
            });
            x += BTN_SIZE + if i + 1 < tail.len() { BTN_GAP } else { 0 };
        }

        let mut sub_rect = None;
        let mut sub_sep = None;
        if show_sub {
            let sub_x = (main_rect.r - sub_w)
                .min(bounds.r - sub_w - 4)
                .max(bounds.l + 4);
            sub_rect = Some(Rect::new(sub_x, sub_y, sub_x + sub_w, sub_y + sub_h));

            let mut sx = sub_x + BAR_PAD;
            let sy = sub_y + BAR_PAD;
            let sizes = [
                (SizePreset::Small, "Tamaño pequeño"),
                (SizePreset::Medium, "Tamaño medio"),
                (SizePreset::Large, "Tamaño grande"),
            ];
            for (i, &(sz, tip)) in sizes.iter().enumerate() {
                buttons.push(ToolbarButton {
                    rect: Rect::new(sx, sy, sx + SUB_BTN_SIZE, sy + SUB_BTN_SIZE),
                    action: ToolbarAction::Size(sz),
                    tooltip: tip,
                });
                sx += SUB_BTN_SIZE + if i + 1 < sizes.len() { BTN_GAP } else { 0 };
            }

            sub_sep = Some(sx + SEP_W / 2);
            sx += SEP_W;

            let color_names = [
                "Rojo",
                "Naranja",
                "Amarillo",
                "Verde",
                "Azul",
                "Blanco",
                "Negro",
            ];
            for (i, &tip) in color_names.iter().enumerate() {
                buttons.push(ToolbarButton {
                    rect: Rect::new(sx, sy, sx + SUB_BTN_SIZE, sy + SUB_BTN_SIZE),
                    action: ToolbarAction::Color(i),
                    tooltip: tip,
                });
                sx += SUB_BTN_SIZE + if i + 1 < color_names.len() { BTN_GAP } else { 0 };
            }
        }

        Self {
            main_rect,
            sub_rect,
            main_seps,
            sub_sep,
            buttons,
        }
    }

    pub fn contains(&self, pt: Point) -> bool {
        self.main_rect.contains(pt) || self.sub_rect.map_or(false, |r| r.contains(pt))
    }

    pub fn hit_test(&self, pt: Point) -> Option<&ToolbarButton> {
        self.buttons.iter().find(|b| b.rect.contains(pt))
    }
}

pub fn render_toolbar(mem: &mut MemBitmap, layout: &ToolbarLayout, st: &ToolbarStateView) {
    let Some(gp) = Graphics::from_hdc(mem.dc) else {
        return;
    };

    let bg = Color::new(28, 28, 34).to_argb(240);
    let border = Color::new(68, 68, 80).to_argb(255);
    let sep_color = Color::new(62, 62, 74).to_argb(255);

    gp.fill_rounded_rect(
        layout.main_rect.l as f32,
        layout.main_rect.t as f32,
        layout.main_rect.width() as f32,
        layout.main_rect.height() as f32,
        6.0,
        bg,
    );
    gp.draw_rounded_rect(
        layout.main_rect.l as f32,
        layout.main_rect.t as f32,
        layout.main_rect.width() as f32,
        layout.main_rect.height() as f32,
        6.0,
        1.0,
        border,
    );
    for &sx in &layout.main_seps {
        gp.draw_line(
            sx as f32,
            (layout.main_rect.t + 7) as f32,
            sx as f32,
            (layout.main_rect.b - 7) as f32,
            1.0,
            sep_color,
        );
    }

    if let Some(sr) = layout.sub_rect {
        gp.fill_rounded_rect(
            sr.l as f32,
            sr.t as f32,
            sr.width() as f32,
            sr.height() as f32,
            6.0,
            bg,
        );
        gp.draw_rounded_rect(
            sr.l as f32,
            sr.t as f32,
            sr.width() as f32,
            sr.height() as f32,
            6.0,
            1.0,
            border,
        );
        if let Some(sx) = layout.sub_sep {
            gp.draw_line(
                sx as f32,
                (sr.t + 6) as f32,
                sx as f32,
                (sr.b - 6) as f32,
                1.0,
                sep_color,
            );
        }
    }

    let mut hovered_btn: Option<&ToolbarButton> = None;
    for btn in &layout.buttons {
        let is_hovered = st.hovered == Some(btn.action);
        if is_hovered {
            hovered_btn = Some(btn);
        }
        let is_active = match btn.action {
            ToolbarAction::Tool(t) => st.active_tool == t,
            ToolbarAction::Size(s) => st.size == s,
            ToolbarAction::Color(i) => st.color_idx == i,
            _ => false,
        };
        let is_enabled = match btn.action {
            ToolbarAction::Undo => st.can_undo,
            ToolbarAction::Redo => st.can_redo,
            _ => true,
        };

        if is_active {
            gp.fill_rounded_rect(
                btn.rect.l as f32,
                btn.rect.t as f32,
                btn.rect.width() as f32,
                btn.rect.height() as f32,
                4.0,
                Color::new(0, 140, 220).to_argb(230),
            );
        } else if is_hovered && is_enabled {
            gp.fill_rounded_rect(
                btn.rect.l as f32,
                btn.rect.t as f32,
                btn.rect.width() as f32,
                btn.rect.height() as f32,
                4.0,
                Color::new(58, 58, 70).to_argb(240),
            );
        }

        draw_button_icon(&gp, btn.rect, btn.action, is_active, is_enabled, st.color_idx);
    }

    if let Some(hb) = hovered_btn {
        let (tw, th) = gp.measure_text(hb.tooltip, 12.0, false);
        let box_w = tw + 12.0;
        let box_h = th + 6.0;
        let mut tx = (hb.rect.l + hb.rect.width() / 2) as f32 - box_w * 0.5;
        tx = tx.clamp(4.0, (mem.w as f32 - box_w - 4.0).max(4.0));
        let ty = if hb.rect.t as f32 - box_h - 8.0 >= 4.0 {
            hb.rect.t as f32 - box_h - 8.0
        } else {
            hb.rect.b as f32 + 8.0
        };
        gp.fill_rounded_rect(tx, ty, box_w, box_h, 4.0, Color::new(18, 18, 22).to_argb(245));
        gp.draw_rounded_rect(
            tx,
            ty,
            box_w,
            box_h,
            4.0,
            1.0,
            Color::new(82, 82, 96).to_argb(255),
        );
        gp.draw_text_centered(
            RectF {
                X: tx,
                Y: ty,
                Width: box_w,
                Height: box_h,
            },
            hb.tooltip,
            12.0,
            false,
            0xFFFFFFFF,
        );
    }
}

fn draw_button_icon(
    gp: &Graphics,
    r: Rect,
    action: ToolbarAction,
    _is_active: bool,
    is_enabled: bool,
    _color_idx: usize,
) {
    let fg = if is_enabled {
        Color::new(238, 238, 244).to_argb(255)
    } else {
        Color::new(115, 115, 126).to_argb(255)
    };
    let cx = (r.l + r.r) as f32 * 0.5;
    let cy = (r.t + r.b) as f32 * 0.5;

    match action {
        ToolbarAction::Tool(Tool::Rect) => {
            gp.draw_rect(cx - 7.0, cy - 5.5, 14.0, 11.0, 1.8, fg);
        }
        ToolbarAction::Tool(Tool::Ellipse) => {
            gp.draw_ellipse(cx - 7.0, cy - 6.0, 14.0, 12.0, 1.8, fg);
        }
        ToolbarAction::Tool(Tool::Arrow) => {
            gp.draw_line(cx - 6.0, cy + 6.0, cx + 6.0, cy - 6.0, 2.0, fg);
            gp.draw_line(cx + 6.0, cy - 6.0, cx + 0.5, cy - 6.0, 2.0, fg);
            gp.draw_line(cx + 6.0, cy - 6.0, cx + 6.0, cy - 0.5, 2.0, fg);
        }
        ToolbarAction::Tool(Tool::Line) => {
            gp.draw_line(cx - 6.5, cy + 6.0, cx + 6.5, cy - 6.0, 2.0, fg);
        }
        ToolbarAction::Tool(Tool::Freehand) => {
            let pts = [
                PointF { X: cx - 7.0, Y: cy + 4.0 },
                PointF { X: cx - 3.0, Y: cy - 4.0 },
                PointF { X: cx + 2.0, Y: cy + 3.0 },
                PointF { X: cx + 7.0, Y: cy - 5.0 },
            ];
            gp.draw_polyline(&pts, 2.0, fg);
        }
        ToolbarAction::Tool(Tool::Highlighter) => {
            gp.draw_line(
                cx - 5.5,
                cy + 4.5,
                cx + 5.5,
                cy - 4.5,
                5.5,
                Color::new(253, 216, 53).to_argb(190),
            );
            gp.draw_line(cx - 6.0, cy + 7.0, cx + 6.0, cy + 7.0, 1.4, fg);
        }
        ToolbarAction::Tool(Tool::Step) => {
            gp.fill_ellipse(cx - 7.5, cy - 7.5, 15.0, 15.0, fg);
            gp.draw_text_centered(
                RectF {
                    X: cx - 7.5,
                    Y: cy - 7.5,
                    Width: 15.0,
                    Height: 15.0,
                },
                "1",
                11.0,
                true,
                Color::new(28, 28, 34).to_argb(255),
            );
        }
        ToolbarAction::Tool(Tool::Text) => {
            gp.draw_text_centered(
                RectF {
                    X: r.l as f32,
                    Y: r.t as f32,
                    Width: r.width() as f32,
                    Height: r.height() as f32,
                },
                "T",
                16.0,
                true,
                fg,
            );
        }
        ToolbarAction::Tool(Tool::Mosaic) => {
            let s = 4.0;
            let x0 = cx - 6.0;
            let y0 = cy - 6.0;
            for row in 0..3 {
                for col in 0..3 {
                    let c = if (row + col) % 2 == 0 {
                        fg
                    } else {
                        Color::new(130, 130, 145).to_argb(200)
                    };
                    gp.fill_rect(x0 + col as f32 * s, y0 + row as f32 * s, s, s, c);
                }
            }
        }
        ToolbarAction::Tool(Tool::None) => {}
        ToolbarAction::Undo => {
            gp.draw_line(cx - 6.0, cy, cx + 5.0, cy, 1.8, fg);
            gp.draw_line(cx - 6.0, cy, cx - 1.5, cy - 4.5, 1.8, fg);
            gp.draw_line(cx - 6.0, cy, cx - 1.5, cy + 4.5, 1.8, fg);
            gp.draw_line(cx + 5.0, cy, cx + 5.0, cy + 4.5, 1.8, fg);
        }
        ToolbarAction::Redo => {
            gp.draw_line(cx - 5.0, cy, cx + 6.0, cy, 1.8, fg);
            gp.draw_line(cx + 6.0, cy, cx + 1.5, cy - 4.5, 1.8, fg);
            gp.draw_line(cx + 6.0, cy, cx + 1.5, cy + 4.5, 1.8, fg);
            gp.draw_line(cx - 5.0, cy, cx - 5.0, cy + 4.5, 1.8, fg);
        }
        ToolbarAction::Pin => {
            gp.draw_ellipse(cx - 4.5, cy - 6.5, 9.0, 9.0, 1.7, fg);
            gp.draw_line(cx, cy + 2.5, cx, cy + 7.5, 1.8, fg);
        }
        ToolbarAction::Save => {
            gp.draw_line(cx, cy - 6.5, cx, cy + 3.0, 1.8, fg);
            gp.draw_line(cx, cy + 3.0, cx - 3.5, cy - 0.5, 1.8, fg);
            gp.draw_line(cx, cy + 3.0, cx + 3.5, cy - 0.5, 1.8, fg);
            let tray = [
                PointF { X: cx - 6.5, Y: cy + 2.5 },
                PointF { X: cx - 6.5, Y: cy + 6.5 },
                PointF { X: cx + 6.5, Y: cy + 6.5 },
                PointF { X: cx + 6.5, Y: cy + 2.5 },
            ];
            gp.draw_polyline(&tray, 1.7, fg);
        }
        ToolbarAction::Copy => {
            let green = Color::new(80, 220, 130).to_argb(255);
            let pts = [
                PointF { X: cx - 6.5, Y: cy + 0.5 },
                PointF { X: cx - 1.5, Y: cy + 5.5 },
                PointF { X: cx + 7.0, Y: cy - 5.0 },
            ];
            gp.draw_polyline(&pts, 2.3, green);
        }
        ToolbarAction::Cancel => {
            let red = Color::new(240, 100, 100).to_argb(255);
            gp.draw_line(cx - 5.5, cy - 5.5, cx + 5.5, cy + 5.5, 2.1, red);
            gp.draw_line(cx + 5.5, cy - 5.5, cx - 5.5, cy + 5.5, 2.1, red);
        }
        ToolbarAction::Size(sz) => {
            let rad = match sz {
                SizePreset::Small => 2.5,
                SizePreset::Medium => 4.2,
                SizePreset::Large => 6.2,
            };
            gp.fill_ellipse(cx - rad, cy - rad, rad * 2.0, rad * 2.0, fg);
        }
        ToolbarAction::Color(idx) => {
            if let Some(&col) = PALETTE.get(idx) {
                let rad = 7.5;
                gp.fill_ellipse(cx - rad, cy - rad, rad * 2.0, rad * 2.0, col.to_argb(255));
                gp.draw_ellipse(
                    cx - rad,
                    cy - rad,
                    rad * 2.0,
                    rad * 2.0,
                    1.2,
                    Color::new(220, 220, 228).to_argb(180),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbar_places_below_when_room_exists() {
        let bounds = Rect::new(0, 0, 1920, 1080);
        let sel = Rect::new(200, 200, 800, 500);
        let layout = ToolbarLayout::compute(sel, bounds, Tool::Arrow);
        assert!(layout.main_rect.t > sel.b);
        let sub = layout.sub_rect.expect("sub bar visible when tool active");
        assert!(sub.t > layout.main_rect.b);
        assert!(bounds.contains(Point::new(layout.main_rect.l, layout.main_rect.t)));
        assert!(bounds.contains(Point::new(sub.r - 1, sub.b - 1)));
    }

    #[test]
    fn toolbar_flips_above_when_near_bottom_edge() {
        let bounds = Rect::new(0, 0, 1920, 1080);
        let sel = Rect::new(200, 400, 900, 1060);
        let layout = ToolbarLayout::compute(sel, bounds, Tool::Rect);
        assert!(layout.main_rect.b < sel.t);
        let sub = layout.sub_rect.unwrap();
        assert!(sub.b < layout.main_rect.t);
    }

    #[test]
    fn toolbar_places_inside_on_fullscreen_selection() {
        let bounds = Rect::new(0, 0, 1920, 1080);
        let layout = ToolbarLayout::compute(bounds, bounds, Tool::None);
        assert!(layout.sub_rect.is_none());
        assert!(layout.main_rect.b <= bounds.b);
        assert!(layout.main_rect.t >= bounds.t);
        assert!(layout.main_rect.r <= bounds.r);
    }

    #[test]
    fn toolbar_hit_test_finds_buttons() {
        let bounds = Rect::new(0, 0, 1920, 1080);
        let sel = Rect::new(100, 100, 800, 400);
        let layout = ToolbarLayout::compute(sel, bounds, Tool::Step);
        for btn in &layout.buttons {
            let center = Point::new((btn.rect.l + btn.rect.r) / 2, (btn.rect.t + btn.rect.b) / 2);
            assert!(layout.contains(center));
            let hit = layout.hit_test(center).expect("button hit at center");
            assert_eq!(hit.action, btn.action);
        }
        assert!(!layout.contains(Point::new(0, 0)));
        assert!(layout.hit_test(Point::new(0, 0)).is_none());
    }
}
