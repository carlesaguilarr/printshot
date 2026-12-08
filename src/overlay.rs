use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreatePen, CreateSolidBrush, DeleteObject, EndPaint, FillRect, FrameRect,
    GetStockObject, InvalidateRect, Rectangle, SelectObject, SetStretchBltMode, StretchBlt,
    COLORONCOLOR, HFONT, HGDIOBJ, NULL_BRUSH, PAINTSTRUCT, PS_SOLID, SRCCOPY,
};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_BACK, VK_CONTROL, VK_DOWN, VK_ESCAPE,
    VK_LEFT, VK_NUMPAD0, VK_NUMPAD9, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetWindowLongPtrW, LoadCursorW,
    RegisterClassExW, SetCursor, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, CREATESTRUCTW,
    CS_DBLCLKS, GWLP_USERDATA, HTCLIENT, IDC_CROSS, IDC_HAND, IDC_IBEAM, IDC_SIZEALL,
    IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, MB_ICONHAND, MB_OK, SW_SHOW, WM_CHAR,
    WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_RBUTTONUP,
    WM_SETCURSOR, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::annotate::{self, Annotation, Color, SizePreset, Tool, PALETTE};
use crate::gdi::{draw_label, lp_x, lp_y, pt_from_win, rgb, wheel_delta, wide, MemBitmap};
use crate::gdip::Graphics;
use crate::geom::{self, Handle, Point, Rect};
use crate::image::Image;
use crate::snap::SnapTree;
use crate::toolbar::{ToolbarAction, ToolbarLayout, ToolbarStateView};
use crate::{capture, clip, pin, save};

pub const CLASS_NAME: &str = "PrintshotOverlay";

#[derive(Debug, Clone, Copy)]
enum Mode {
    Hover,
    Pressing { start: Point },
    Dragging { start: Point },
    Selected,
    Moving { grab: (i32, i32) },
    Resizing { handle: Handle, base: Rect },
    Drawing { start: Point },
    TextEditing { pos: Point },
}

#[derive(Debug, Clone, Copy)]
enum FinishAction {
    Copy,
    Save,
    Pin,
}

struct OverlayState {
    img: Image,
    origin: Point,
    bounds: Rect,
    src_mem: MemBitmap,
    dim_mem: MemBitmap,
    back_mem: MemBitmap,
    font: HFONT,
    tree: SnapTree,
    chain: Vec<Rect>,
    level: usize,
    sel: Option<Rect>,
    cursor: Point,
    mode: Mode,
    annotations: Vec<Annotation>,
    redo_stack: Vec<Annotation>,
    active_tool: Tool,
    color_idx: usize,
    size: SizePreset,
    draft: Option<Annotation>,
    pending_surrogate: Option<u16>,
    hovered_btn: Option<ToolbarAction>,
}

impl OverlayState {
    fn active_rect(&self) -> Option<Rect> {
        match self.mode {
            Mode::Hover | Mode::Pressing { .. } => self.chain.get(self.level).copied(),
            Mode::Dragging { .. }
            | Mode::Selected
            | Mode::Moving { .. }
            | Mode::Resizing { .. }
            | Mode::Drawing { .. }
            | Mode::TextEditing { .. } => self.sel,
        }
    }

    fn toolbar_layout(&self) -> Option<ToolbarLayout> {
        let sel = self.sel?;
        if matches!(
            self.mode,
            Mode::Selected | Mode::Drawing { .. } | Mode::TextEditing { .. }
        ) {
            Some(ToolbarLayout::compute(sel, self.bounds, self.active_tool))
        } else {
            None
        }
    }

    fn toolbar_view(&self) -> ToolbarStateView {
        ToolbarStateView {
            active_tool: self.active_tool,
            color_idx: self.color_idx,
            size: self.size,
            can_undo: !self.annotations.is_empty(),
            can_redo: !self.redo_stack.is_empty(),
            hovered: self.hovered_btn,
        }
    }
}

impl Drop for OverlayState {
    fn drop(&mut self) {
        unsafe {
            if !self.font.is_null() {
                DeleteObject(self.font as HGDIOBJ);
            }
        }
    }
}

pub fn register_class(hinstance: *mut core::ffi::c_void) -> bool {
    let cls = wide(CLASS_NAME);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_DBLCLKS,
        lpfnWndProc: Some(wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: null_mut(),
        hCursor: null_mut(),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: cls.as_ptr(),
        hIconSm: null_mut(),
    };
    unsafe { RegisterClassExW(&wc) != 0 }
}

pub fn open() {
    if crate::has_overlay() {
        return;
    }

    let vr = capture::virtual_screen_rect();
    let mut tree = SnapTree::build(vr);
    let (img, origin) = match capture::capture_virtual_screen() {
        Some(res) => res,
        None => {
            eprintln!("overlay: no se pudo capturar la pantalla");
            unsafe {
                MessageBeep(MB_ICONHAND);
            }
            return;
        }
    };

    tree.offset_all(-origin.x, -origin.y);

    let w = img.width as i32;
    let h = img.height as i32;
    let Some(src_mem) = MemBitmap::from_image(&img) else {
        return;
    };
    let Some(dim_mem) = MemBitmap::from_image(&img.dimmed(0.5)) else {
        return;
    };
    let Some(back_mem) = MemBitmap::new(w, h) else {
        return;
    };
    let font = crate::gdi::create_ui_font(-15);

    let mut pt: POINT = unsafe { std::mem::zeroed() };
    unsafe {
        GetCursorPos(&mut pt);
    }
    let cursor = Point::new(pt.x - origin.x, pt.y - origin.y);
    let chain = tree.hit_chain(cursor);
    let level = chain.len().saturating_sub(1);

    let state = Box::new(OverlayState {
        img,
        origin,
        bounds: Rect::new(0, 0, w, h),
        src_mem,
        dim_mem,
        back_mem,
        font,
        tree,
        chain,
        level,
        sel: None,
        cursor,
        mode: Mode::Hover,
        annotations: Vec::new(),
        redo_stack: Vec::new(),
        active_tool: Tool::None,
        color_idx: 0,
        size: SizePreset::Medium,
        draft: None,
        pending_surrogate: None,
        hovered_btn: None,
    });

    let cls = wide(CLASS_NAME);
    let title = wide("Printshot Overlay");
    let raw_ptr = Box::into_raw(state);
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            origin.x,
            origin.y,
            w,
            h,
            null_mut(),
            null_mut(),
            crate::hinstance(),
            raw_ptr as *const core::ffi::c_void,
        )
    };
    if hwnd.is_null() {
        unsafe {
            drop(Box::from_raw(raw_ptr));
        }
        return;
    }

    crate::set_overlay(Some(hwnd));
    eprintln!("overlay opened");
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
    }
}

pub fn pin_current() {
    let Some(hwnd) = crate::get_overlay() else {
        return;
    };
    finish(hwnd, FinishAction::Pin);
}

fn commit_text_draft(st: &mut OverlayState) {
    if matches!(st.mode, Mode::TextEditing { .. }) {
        st.pending_surrogate = None;
        if let Some(ann) = st.draft.take() {
            if let Annotation::Text { ref text, .. } = ann {
                if !text.trim().is_empty() {
                    st.annotations.push(ann);
                    st.redo_stack.clear();
                }
            }
        }
        st.mode = Mode::Selected;
    }
}

fn finish(hwnd: HWND, action: FinishAction) {
    let extracted: Option<(Image, Point)> = unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OverlayState;
        if ptr.is_null() {
            None
        } else {
            let st = &mut *ptr;
            commit_text_draft(st);
            st.active_rect().and_then(|r| {
                annotate::bake_annotations(&st.img, r, &st.annotations)
                    .map(|baked| (baked, Point::new(st.origin.x + r.l, st.origin.y + r.t)))
            })
        }
    };

    if let Some((cropped, screen_pos)) = extracted {
        crate::set_last_capture(cropped.clone());
        unsafe {
            DestroyWindow(hwnd);
        }
        match action {
            FinishAction::Copy => {
                if let Err(e) = clip::copy_image(&cropped) {
                    eprintln!("overlay: error copiando al portapapeles: {e}");
                    unsafe {
                        MessageBeep(MB_ICONHAND);
                    }
                }
            }
            FinishAction::Save => match save::save_png(&cropped) {
                Ok(p) => eprintln!("Captura guardada en {}", p.display()),
                Err(e) => {
                    eprintln!("overlay: error guardando PNG: {e}");
                    unsafe {
                        MessageBeep(MB_ICONHAND);
                    }
                }
            },
            FinishAction::Pin => {
                pin::create(cropped, screen_pos.x, screen_pos.y);
            }
        }
    } else {
        unsafe {
            DestroyWindow(hwnd);
        }
    }
}

fn clamp_to_sel(sel: Rect, pt: Point) -> Point {
    if sel.is_empty() {
        return pt;
    }
    Point::new(
        pt.x.clamp(sel.l, sel.r - 1),
        pt.y.clamp(sel.t, sel.b - 1),
    )
}

fn start_drawing(st: &mut OverlayState, pt: Point) {
    let Some(sel) = st.sel else {
        return;
    };
    let pt = clamp_to_sel(sel, pt);
    let color = PALETTE[st.color_idx];
    let width = st.size.stroke_width();

    match st.active_tool {
        Tool::None => {}
        Tool::Text => {
            st.draft = Some(Annotation::Text {
                pos: pt,
                text: String::new(),
                color,
                size: st.size.font_size(),
            });
            st.pending_surrogate = None;
            st.mode = Mode::TextEditing { pos: pt };
        }
        Tool::Rect => {
            st.draft = Some(Annotation::Rect {
                rect: Rect::from_points(pt, pt),
                color,
                width,
            });
            st.mode = Mode::Drawing { start: pt };
        }
        Tool::Ellipse => {
            st.draft = Some(Annotation::Ellipse {
                rect: Rect::from_points(pt, pt),
                color,
                width,
            });
            st.mode = Mode::Drawing { start: pt };
        }
        Tool::Arrow => {
            st.draft = Some(Annotation::Arrow {
                start: pt,
                end: pt,
                color,
                width,
            });
            st.mode = Mode::Drawing { start: pt };
        }
        Tool::Line => {
            st.draft = Some(Annotation::Line {
                start: pt,
                end: pt,
                color,
                width,
            });
            st.mode = Mode::Drawing { start: pt };
        }
        Tool::Freehand => {
            st.draft = Some(Annotation::Freehand {
                points: vec![pt],
                color,
                width,
            });
            st.mode = Mode::Drawing { start: pt };
        }
        Tool::Highlighter => {
            st.draft = Some(Annotation::Highlighter {
                points: vec![pt],
                color,
                width,
            });
            st.mode = Mode::Drawing { start: pt };
        }
        Tool::Step => {
            let number = annotate::next_step_number(&st.annotations);
            st.draft = Some(Annotation::Step {
                pos: pt,
                target: None,
                number,
                color,
                radius: st.size.step_radius(),
            });
            st.mode = Mode::Drawing { start: pt };
        }
        Tool::Mosaic => {
            st.draft = Some(Annotation::Mosaic {
                rect: Rect::from_points(pt, pt),
                block: st.size.mosaic_block(),
            });
            st.mode = Mode::Drawing { start: pt };
        }
    }
}

fn update_drawing(st: &mut OverlayState, start: Point, raw_pt: Point, shift: bool) {
    let pt = if let Some(sel) = st.sel {
        clamp_to_sel(sel, raw_pt)
    } else {
        raw_pt
    };
    let sel_bounds = st.sel.unwrap_or(st.bounds);

    match &mut st.draft {
        Some(Annotation::Rect { rect, .. }) | Some(Annotation::Ellipse { rect, .. }) => {
            let p = if shift {
                geom::constrain_square(start, pt)
            } else {
                pt
            };
            *rect = Rect::from_points(start, p).clamp_to(sel_bounds);
        }
        Some(Annotation::Mosaic { rect, .. }) => {
            *rect = Rect::from_points(start, pt).clamp_to(sel_bounds);
        }
        Some(Annotation::Arrow { end, .. }) | Some(Annotation::Line { end, .. }) => {
            let p = if shift {
                geom::snap_angle_45(start, pt)
            } else {
                pt
            };
            *end = clamp_to_sel(sel_bounds, p);
        }
        Some(Annotation::Freehand { points, .. }) => {
            if let Some(&last) = points.last() {
                if (pt.x - last.x).abs() + (pt.y - last.y).abs() >= 2 {
                    points.push(pt);
                }
            }
        }
        Some(Annotation::Highlighter { points, .. }) => {
            if shift {
                let p = clamp_to_sel(sel_bounds, geom::snap_angle_45(start, pt));
                points.clear();
                points.push(start);
                points.push(p);
            } else if let Some(&last) = points.last() {
                if (pt.x - last.x).abs() + (pt.y - last.y).abs() >= 2 {
                    points.push(pt);
                }
            }
        }
        Some(Annotation::Step { pos, target, .. }) => {
            let dist = ((pt.x - pos.x) as f64).hypot((pt.y - pos.y) as f64);
            if dist >= 8.0 {
                let p = if shift {
                    clamp_to_sel(sel_bounds, geom::snap_angle_45(*pos, pt))
                } else {
                    pt
                };
                *target = Some(p);
            } else {
                *target = None;
            }
        }
        _ => {}
    }
}

fn finish_drawing(st: &mut OverlayState) {
    if let Some(ann) = st.draft.take() {
        let valid = match &ann {
            Annotation::Rect { rect, .. }
            | Annotation::Ellipse { rect, .. }
            | Annotation::Mosaic { rect, .. } => rect.width() >= 2 && rect.height() >= 2,
            Annotation::Arrow { start, end, .. } | Annotation::Line { start, end, .. } => {
                ((end.x - start.x) as f64).hypot((end.y - start.y) as f64) >= 3.0
            }
            Annotation::Freehand { points, .. } | Annotation::Highlighter { points, .. } => {
                !points.is_empty()
            }
            Annotation::Step { .. } => true,
            Annotation::Text { text, .. } => !text.trim().is_empty(),
        };
        if valid {
            st.annotations.push(ann);
            st.redo_stack.clear();
        }
    }
    st.mode = Mode::Selected;
}

fn undo_annotation(st: &mut OverlayState) {
    if let Some(ann) = st.annotations.pop() {
        st.redo_stack.push(ann);
    }
}

fn redo_annotation(st: &mut OverlayState) {
    if let Some(ann) = st.redo_stack.pop() {
        st.annotations.push(ann);
    }
}

fn toggle_tool(st: &mut OverlayState, tool: Tool) {
    if st.active_tool == tool {
        st.active_tool = Tool::None;
    } else {
        st.active_tool = tool;
    }
}

fn paint_text_editing_box(st: &mut OverlayState, pos: Point) {
    let (text, size) = match &st.draft {
        Some(Annotation::Text { text, size, .. }) => (text.clone(), *size),
        _ => return,
    };
    let Some(gp) = Graphics::from_hdc(st.back_mem.dc) else {
        return;
    };
    if let Some(sel) = st.sel {
        gp.set_clip(sel);
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let line_h = size * 1.25;
    let mut max_w = 24.0f32;
    let mut last_w = 0.0f32;
    for (idx, line) in lines.iter().enumerate() {
        let (lw, _) = gp.measure_text(line, size, true);
        let w = if line.is_empty() { 0.0 } else { lw };
        if w + 10.0 > max_w {
            max_w = w + 10.0;
        }
        if idx + 1 == lines.len() {
            last_w = w;
        }
    }
    let box_h = (lines.len().max(1) as f32) * line_h + 6.0;
    let bx = pos.x as f32 - 4.0;
    let by = pos.y as f32 - 2.0;
    gp.draw_rounded_rect(
        bx,
        by,
        max_w + 8.0,
        box_h,
        3.0,
        1.2,
        Color::new(0, 174, 255).to_argb(230),
    );
    let caret_x = pos.x as f32 + last_w + 2.0;
    let caret_y = pos.y as f32 + ((lines.len().saturating_sub(1)) as f32) * line_h + 2.0;
    gp.draw_line(
        caret_x,
        caret_y,
        caret_x,
        caret_y + size,
        1.8,
        0xFFFFFFFF,
    );
}

fn paint_overlay(hwnd: HWND, st: &mut OverlayState) {
    let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    if hdc.is_null() {
        return;
    }

    let back = st.back_mem.dc;
    let w = st.bounds.width();
    let h = st.bounds.height();

    unsafe {
        BitBlt(back, 0, 0, w, h, st.dim_mem.dc, 0, 0, SRCCOPY);
    }

    if let Some(r) = st.active_rect() {
        if !r.is_empty() {
            unsafe {
                BitBlt(
                    back,
                    r.l,
                    r.t,
                    r.width(),
                    r.height(),
                    st.src_mem.dc,
                    r.l,
                    r.t,
                    SRCCOPY,
                );
            }

            if st.sel.is_some() && (!st.annotations.is_empty() || st.draft.is_some()) {
                annotate::render_annotations(
                    &mut st.back_mem,
                    Point::new(0, 0),
                    r,
                    &st.annotations,
                    st.draft.as_ref(),
                );
            }

            if let Mode::TextEditing { pos } = st.mode {
                paint_text_editing_box(st, pos);
            }

            let back = st.back_mem.dc;
            unsafe {
                let accent = rgb(0, 174, 255);
                let pen = CreatePen(PS_SOLID as i32, 2, accent);
                let old_pen = SelectObject(back, pen as HGDIOBJ);
                let old_brush = SelectObject(back, GetStockObject(NULL_BRUSH as i32));
                Rectangle(back, r.l, r.t, r.r, r.b);
                SelectObject(back, old_brush);
                SelectObject(back, old_pen);
                DeleteObject(pen as HGDIOBJ);

                if st.active_tool == Tool::None
                    && matches!(
                        st.mode,
                        Mode::Selected | Mode::Moving { .. } | Mode::Resizing { .. }
                    )
                {
                    let hbrush = CreateSolidBrush(accent);
                    let pts = [
                        (r.l, r.t),
                        ((r.l + r.r) / 2, r.t),
                        (r.r, r.t),
                        (r.r, (r.t + r.b) / 2),
                        (r.r, r.b),
                        ((r.l + r.r) / 2, r.b),
                        (r.l, r.b),
                        (r.l, (r.t + r.b) / 2),
                    ];
                    for (hx, hy) in pts {
                        let hr = RECT {
                            left: hx - 3,
                            top: hy - 3,
                            right: hx + 3,
                            bottom: hy + 3,
                        };
                        FillRect(back, &hr, hbrush);
                    }
                    DeleteObject(hbrush as HGDIOBJ);
                }
            }

            let dim_text = format!("{} × {}", r.width(), r.height());
            let (_, est_h) = crate::gdi::measure_text(back, st.font, &dim_text);
            let box_h = est_h + 6;
            let lx = r.l.clamp(0, (w - 120).max(0));
            let ly = if r.t - box_h - 4 >= 0 {
                r.t - box_h - 4
            } else {
                (r.t + 4).min((h - box_h).max(0))
            };
            draw_label(
                back,
                st.font,
                lx,
                ly,
                &dim_text,
                rgb(24, 24, 28),
                rgb(255, 255, 255),
            );
        }
    }

    if let Some(layout) = st.toolbar_layout() {
        let view = st.toolbar_view();
        crate::toolbar::render_toolbar(&mut st.back_mem, &layout, &view);
    }

    if matches!(
        st.mode,
        Mode::Hover | Mode::Pressing { .. } | Mode::Dragging { .. } | Mode::Resizing { .. }
    ) {
        draw_magnifier(st, st.back_mem.dc, w, h);
    }

    unsafe {
        BitBlt(hdc, 0, 0, w, h, st.back_mem.dc, 0, 0, SRCCOPY);
        EndPaint(hwnd, &ps);
    }
}

fn draw_magnifier(st: &OverlayState, back: windows_sys::Win32::Graphics::Gdi::HDC, w: i32, h: i32) {
    let mag_size = 120; // 15 * 8
    let pad = 2;
    let info_h = 46;
    let card_w = mag_size + pad * 2;
    let card_h = mag_size + info_h + pad * 2;

    let mut x = st.cursor.x + 16;
    let mut y = st.cursor.y + 16;
    if x + card_w > w {
        x = (st.cursor.x - 16 - card_w).max(0);
    }
    if y + card_h > h {
        y = (st.cursor.y - 16 - card_h).max(0);
    }

    let box_x = x + pad;
    let box_y = y + pad;

    unsafe {
        let bg_brush = CreateSolidBrush(rgb(20, 20, 24));
        let card_rc = RECT {
            left: x,
            top: y,
            right: x + card_w,
            bottom: y + card_h,
        };
        FillRect(back, &card_rc, bg_brush);
        DeleteObject(bg_brush as HGDIOBJ);

        let black_brush = CreateSolidBrush(rgb(0, 0, 0));
        let mag_rc = RECT {
            left: box_x,
            top: box_y,
            right: box_x + mag_size,
            bottom: box_y + mag_size,
        };
        FillRect(back, &mag_rc, black_brush);
        DeleteObject(black_brush as HGDIOBJ);

        let src_l = (st.cursor.x - 7).max(0);
        let src_t = (st.cursor.y - 7).max(0);
        let src_r = (st.cursor.x + 8).min(w);
        let src_b = (st.cursor.y + 8).min(h);
        if src_r > src_l && src_b > src_t {
            let dst_x = box_x + (src_l - (st.cursor.x - 7)) * 8;
            let dst_y = box_y + (src_t - (st.cursor.y - 7)) * 8;
            let dst_w = (src_r - src_l) * 8;
            let dst_h = (src_b - src_t) * 8;
            SetStretchBltMode(back, COLORONCOLOR as i32);
            StretchBlt(
                back,
                dst_x,
                dst_y,
                dst_w,
                dst_h,
                st.src_mem.dc,
                src_l,
                src_t,
                src_r - src_l,
                src_b - src_t,
                SRCCOPY,
            );
        }

        let center_rc = RECT {
            left: box_x + 7 * 8,
            top: box_y + 7 * 8,
            right: box_x + 8 * 8,
            bottom: box_y + 8 * 8,
        };
        let cyan_brush = CreateSolidBrush(rgb(0, 174, 255));
        FrameRect(back, &center_rc, cyan_brush);
        DeleteObject(cyan_brush as HGDIOBJ);

        let border_brush = CreateSolidBrush(rgb(80, 80, 92));
        FrameRect(back, &card_rc, border_brush);
        DeleteObject(border_brush as HGDIOBJ);
    }

    let sx = st.cursor.x + st.origin.x;
    let sy = st.cursor.y + st.origin.y;
    let (r, g, b) = st.img.pixel(st.cursor.x, st.cursor.y).unwrap_or((0, 0, 0));
    let coord_line = format!("{sx}, {sy}");
    let hex_line = format!("#{r:02X}{g:02X}{b:02X}");

    draw_label(
        back,
        st.font,
        box_x,
        box_y + mag_size + 2,
        &coord_line,
        rgb(20, 20, 24),
        rgb(230, 230, 235),
    );
    draw_label(
        back,
        st.font,
        box_x,
        box_y + mag_size + 22,
        &hex_line,
        rgb(20, 20, 24),
        rgb(0, 196, 255),
    );
}

fn handle_move(st: &mut OverlayState, pt: Point, shift: bool) {
    st.cursor = pt;
    st.hovered_btn = st
        .toolbar_layout()
        .and_then(|l| l.hit_test(pt).map(|b| b.action));

    match st.mode {
        Mode::Hover => {
            let new_chain = st.tree.hit_chain(pt);
            if new_chain.last() != st.chain.last() {
                st.level = new_chain.len().saturating_sub(1);
            } else if !new_chain.is_empty() {
                st.level = st.level.min(new_chain.len() - 1);
            } else {
                st.level = 0;
            }
            st.chain = new_chain;
        }
        Mode::Pressing { start } => {
            if (pt.x - start.x).abs() > 3 || (pt.y - start.y).abs() > 3 {
                st.mode = Mode::Dragging { start };
                st.sel = Some(Rect::from_points(start, pt).clamp_to(st.bounds));
            }
        }
        Mode::Dragging { start } => {
            st.sel = Some(Rect::from_points(start, pt).clamp_to(st.bounds));
        }
        Mode::Moving { grab } => {
            if let Some(s) = st.sel {
                let target_l = pt.x - grab.0;
                let target_t = pt.y - grab.1;
                st.sel = Some(geom::move_within(
                    s,
                    target_l - s.l,
                    target_t - s.t,
                    st.bounds,
                ));
            }
        }
        Mode::Resizing { handle, base } => {
            let clamped = Point::new(
                pt.x.clamp(st.bounds.l, st.bounds.r),
                pt.y.clamp(st.bounds.t, st.bounds.b),
            );
            st.sel = Some(geom::resize(base, handle, clamped).clamp_to(st.bounds));
        }
        Mode::Drawing { start } => {
            update_drawing(st, start, pt, shift);
        }
        Mode::Selected | Mode::TextEditing { .. } => {}
    }
}

unsafe fn execute_toolbar_action(hwnd: HWND, ptr: *mut OverlayState, action: ToolbarAction) {
    let mut side_effect: Option<FinishAction> = None;
    let mut cancel = false;
    {
        let st = &mut *ptr;
        match action {
            ToolbarAction::Tool(t) => toggle_tool(st, t),
            ToolbarAction::Size(s) => st.size = s,
            ToolbarAction::Color(i) => {
                if i < PALETTE.len() {
                    st.color_idx = i;
                }
            }
            ToolbarAction::Undo => undo_annotation(st),
            ToolbarAction::Redo => redo_annotation(st),
            ToolbarAction::Pin => side_effect = Some(FinishAction::Pin),
            ToolbarAction::Save => side_effect = Some(FinishAction::Save),
            ToolbarAction::Copy => side_effect = Some(FinishAction::Copy),
            ToolbarAction::Cancel => cancel = true,
        }
    }
    if cancel {
        DestroyWindow(hwnd);
    } else if let Some(act) = side_effect {
        finish(hwnd, act);
    } else {
        InvalidateRect(hwnd, null(), 0);
    }
}

unsafe fn handle_left_down(hwnd: HWND, ptr: *mut OverlayState, pt: Point) {
    enum PostClick {
        None,
        Capture,
        Toolbar(ToolbarAction),
    }

    let post = {
        let st = &mut *ptr;
        st.cursor = pt;

        if let Some(layout) = st.toolbar_layout() {
            if layout.contains(pt) {
                commit_text_draft(st);
                if let Some(btn) = layout.hit_test(pt) {
                    PostClick::Toolbar(btn.action)
                } else {
                    PostClick::None
                }
            } else {
                handle_canvas_left_down(st, pt)
            }
        } else {
            handle_canvas_left_down(st, pt)
        }
    };

    match post {
        PostClick::None => {
            InvalidateRect(hwnd, null(), 0);
        }
        PostClick::Capture => {
            InvalidateRect(hwnd, null(), 0);
            SetCapture(hwnd);
        }
        PostClick::Toolbar(action) => {
            execute_toolbar_action(hwnd, ptr, action);
        }
    }

    fn handle_canvas_left_down(st: &mut OverlayState, pt: Point) -> PostClick {
        if matches!(st.mode, Mode::TextEditing { .. }) {
            commit_text_draft(st);
            if st.active_tool == Tool::Text {
                if st.sel.map_or(false, |s| s.contains(pt)) {
                    start_drawing(st, pt);
                }
            }
            return PostClick::None;
        }

        match st.mode {
            Mode::Hover => {
                st.mode = Mode::Pressing { start: pt };
                PostClick::Capture
            }
            Mode::Selected => {
                if st.active_tool != Tool::None {
                    if st.sel.map_or(false, |s| s.contains(pt)) {
                        start_drawing(st, pt);
                        if matches!(st.mode, Mode::Drawing { .. }) {
                            PostClick::Capture
                        } else {
                            PostClick::None
                        }
                    } else {
                        PostClick::None
                    }
                } else if let Some(s) = st.sel {
                    match geom::hit_handle(s, pt, 6) {
                        Handle::Inside => {
                            st.mode = Mode::Moving {
                                grab: (pt.x - s.l, pt.y - s.t),
                            };
                            PostClick::Capture
                        }
                        Handle::Outside => {
                            if st.annotations.is_empty() {
                                st.mode = Mode::Pressing { start: pt };
                                PostClick::Capture
                            } else {
                                PostClick::None
                            }
                        }
                        h => {
                            st.mode = Mode::Resizing { handle: h, base: s };
                            PostClick::Capture
                        }
                    }
                } else {
                    st.mode = Mode::Pressing { start: pt };
                    PostClick::Capture
                }
            }
            _ => PostClick::None,
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lp as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return DefWindowProcW(hwnd, msg, wp, lp);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OverlayState;
    if msg == WM_NCDESTROY {
        if !ptr.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
        }
        return 0;
    }

    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }

    match msg {
        WM_DPICHANGED => 0,
        WM_ERASEBKGND => 1,
        WM_DESTROY => {
            crate::set_overlay(None);
            eprintln!("overlay closed");
            0
        }
        WM_PAINT => {
            let st = &mut *ptr;
            paint_overlay(hwnd, st);
            0
        }
        WM_SETCURSOR => {
            if ((lp as u32) & 0xFFFF) == HTCLIENT {
                let st = &*ptr;
                let over_toolbar = st
                    .toolbar_layout()
                    .map_or(false, |l| l.contains(st.cursor));
                let id = if over_toolbar {
                    IDC_HAND
                } else {
                    match st.mode {
                        Mode::Selected | Mode::Drawing { .. } | Mode::TextEditing { .. }
                            if st.active_tool == Tool::Text =>
                        {
                            IDC_IBEAM
                        }
                        Mode::Selected | Mode::Drawing { .. } if st.active_tool != Tool::None => {
                            IDC_CROSS
                        }
                        Mode::Selected | Mode::Moving { .. } | Mode::Resizing { .. } => {
                            if let Some(s) = st.sel {
                                match geom::hit_handle(s, st.cursor, 6) {
                                    Handle::NW | Handle::SE => IDC_SIZENWSE,
                                    Handle::NE | Handle::SW => IDC_SIZENESW,
                                    Handle::W | Handle::E => IDC_SIZEWE,
                                    Handle::N | Handle::S => IDC_SIZENS,
                                    Handle::Inside => IDC_SIZEALL,
                                    Handle::Outside => IDC_CROSS,
                                }
                            } else {
                                IDC_CROSS
                            }
                        }
                        _ => IDC_CROSS,
                    }
                };
                SetCursor(LoadCursorW(null_mut(), id));
                return 1;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_MOUSEMOVE => {
            let pt = Point::new(lp_x(lp), lp_y(lp));
            let shift = GetKeyState(VK_SHIFT as i32) < 0;
            {
                let st = &mut *ptr;
                handle_move(st, pt, shift);
            }
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_LBUTTONDOWN => {
            let pt = Point::new(lp_x(lp), lp_y(lp));
            handle_left_down(hwnd, ptr, pt);
            0
        }
        WM_LBUTTONUP => {
            ReleaseCapture();
            {
                let st = &mut *ptr;
                match st.mode {
                    Mode::Pressing { .. } => {
                        if let Some(&r) = st.chain.get(st.level) {
                            st.sel = Some(r);
                            st.mode = Mode::Selected;
                        } else {
                            st.sel = None;
                            st.mode = Mode::Hover;
                        }
                    }
                    Mode::Dragging { .. } | Mode::Moving { .. } | Mode::Resizing { .. } => {
                        if st.sel.map_or(true, |r| r.is_empty()) {
                            st.sel = None;
                            st.mode = Mode::Hover;
                        } else {
                            st.mode = Mode::Selected;
                        }
                    }
                    Mode::Drawing { .. } => {
                        finish_drawing(st);
                    }
                    _ => {}
                }
            }
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_LBUTTONDBLCLK => {
            let pt = Point::new(lp_x(lp), lp_y(lp));
            let (dbl_copy, is_drawing_mode) = {
                let st = &*ptr;
                let over_bar = st.toolbar_layout().map_or(false, |l| l.contains(pt));
                let copy = matches!(st.mode, Mode::Selected)
                    && st.active_tool == Tool::None
                    && !over_bar
                    && st.sel.map_or(false, |r| r.contains(pt));
                let drawing_mode = st.active_tool != Tool::None || over_bar;
                (copy, drawing_mode)
            };
            if dbl_copy {
                finish(hwnd, FinishAction::Copy);
            } else if is_drawing_mode {
                handle_left_down(hwnd, ptr, pt);
            }
            0
        }
        WM_RBUTTONUP => {
            let mut close = false;
            {
                let st = &mut *ptr;
                match st.mode {
                    Mode::Drawing { .. } | Mode::TextEditing { .. } => {
                        st.draft = None;
                        st.pending_surrogate = None;
                        st.mode = Mode::Selected;
                    }
                    _ if st.active_tool != Tool::None => {
                        st.active_tool = Tool::None;
                    }
                    _ if !st.annotations.is_empty() => {
                        undo_annotation(st);
                    }
                    _ if matches!(st.mode, Mode::Selected) || st.sel.is_some() => {
                        st.sel = None;
                        st.mode = Mode::Hover;
                        let mut gp: POINT = std::mem::zeroed();
                        GetCursorPos(&mut gp);
                        let pt = Point::new(
                            pt_from_win(gp).x - st.origin.x,
                            pt_from_win(gp).y - st.origin.y,
                        );
                        handle_move(st, pt, false);
                    }
                    _ => {
                        close = true;
                    }
                }
            }
            if close {
                DestroyWindow(hwnd);
            } else {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = wheel_delta(wp);
            let changed = {
                let st = &mut *ptr;
                if matches!(st.mode, Mode::Hover) && !st.chain.is_empty() {
                    if delta > 0 {
                        st.level = st.level.saturating_sub(1);
                    } else if delta < 0 {
                        st.level = (st.level + 1).min(st.chain.len() - 1);
                    }
                    true
                } else if matches!(st.mode, Mode::Selected) && st.active_tool != Tool::None {
                    if delta > 0 {
                        st.size = st.size.step_up();
                    } else if delta < 0 {
                        st.size = st.size.step_down();
                    }
                    true
                } else {
                    false
                }
            };
            if changed {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_CHAR => {
            let code = wp as u16;
            let changed = {
                let st = &mut *ptr;
                if matches!(st.mode, Mode::TextEditing { .. }) {
                    let ch = if (0xD800..=0xDBFF).contains(&code) {
                        st.pending_surrogate = Some(code);
                        None
                    } else if (0xDC00..=0xDFFF).contains(&code) {
                        if let Some(hi) = st.pending_surrogate.take() {
                            char::decode_utf16([hi, code]).next().and_then(|r| r.ok())
                        } else {
                            None
                        }
                    } else {
                        st.pending_surrogate = None;
                        if code < 0x20 || code == 0x7F {
                            None
                        } else {
                            char::from_u32(code as u32)
                        }
                    };
                    if let (Some(c), Some(Annotation::Text { text, .. })) = (ch, &mut st.draft) {
                        text.push(c);
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            };
            if changed {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_KEYDOWN => {
            let vk = wp as u16;
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            let shift = GetKeyState(VK_SHIFT as i32) < 0;

            let is_text_editing = matches!((&*ptr).mode, Mode::TextEditing { .. });
            if is_text_editing {
                if vk == VK_ESCAPE {
                    {
                        let st = &mut *ptr;
                        st.draft = None;
                        st.pending_surrogate = None;
                        st.mode = Mode::Selected;
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if vk == VK_RETURN {
                    {
                        let st = &mut *ptr;
                        if shift {
                            if let Some(Annotation::Text { text, .. }) = &mut st.draft {
                                text.push('\n');
                            }
                        } else {
                            commit_text_draft(st);
                        }
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if vk == VK_BACK {
                    {
                        let st = &mut *ptr;
                        if let Some(Annotation::Text { text, .. }) = &mut st.draft {
                            text.pop();
                        }
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if ctrl && vk == b'C' as u16 {
                    finish(hwnd, FinishAction::Copy);
                    return 0;
                }
                if ctrl && vk == b'S' as u16 {
                    finish(hwnd, FinishAction::Save);
                    return 0;
                }
                return 0;
            }

            if vk == VK_ESCAPE {
                DestroyWindow(hwnd);
                return 0;
            }
            if ctrl && vk == b'Z' as u16 {
                {
                    let st = &mut *ptr;
                    if shift {
                        redo_annotation(st);
                    } else {
                        undo_annotation(st);
                    }
                }
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
            if ctrl && vk == b'Y' as u16 {
                {
                    let st = &mut *ptr;
                    redo_annotation(st);
                }
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
            if vk == VK_RETURN || (ctrl && vk == b'C' as u16) {
                finish(hwnd, FinishAction::Copy);
                return 0;
            }
            if ctrl && vk == b'S' as u16 {
                finish(hwnd, FinishAction::Save);
                return 0;
            }

            if !ctrl && matches!((&*ptr).mode, Mode::Selected) {
                let tool_opt = match vk {
                    0x31 => Some(Tool::Rect),
                    0x32 => Some(Tool::Ellipse),
                    0x33 => Some(Tool::Arrow),
                    0x34 => Some(Tool::Line),
                    0x35 => Some(Tool::Freehand),
                    0x36 => Some(Tool::Highlighter),
                    0x37 => Some(Tool::Step),
                    0x38 => Some(Tool::Text),
                    0x39 => Some(Tool::Mosaic),
                    v if v >= VK_NUMPAD0 + 1 && v <= VK_NUMPAD9 => {
                        let tools = [
                            Tool::Rect,
                            Tool::Ellipse,
                            Tool::Arrow,
                            Tool::Line,
                            Tool::Freehand,
                            Tool::Highlighter,
                            Tool::Step,
                            Tool::Text,
                            Tool::Mosaic,
                        ];
                        Some(tools[(v - (VK_NUMPAD0 + 1)) as usize])
                    }
                    0x30 | VK_NUMPAD0 => Some(Tool::None),
                    v if v == b'V' as u16 => Some(Tool::None),
                    _ => None,
                };
                if let Some(t) = tool_opt {
                    {
                        let st = &mut *ptr;
                        if t == Tool::None {
                            st.active_tool = Tool::None;
                        } else {
                            toggle_tool(st, t);
                        }
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
            }

            if !ctrl && vk == b'C' as u16 {
                let hex = {
                    let st = &*ptr;
                    if matches!(st.mode, Mode::Hover) {
                        st.img
                            .pixel(st.cursor.x, st.cursor.y)
                            .map(|(r, g, b)| format!("#{r:02X}{g:02X}{b:02X}"))
                    } else {
                        None
                    }
                };
                if let Some(h) = hex {
                    if let Err(e) = clip::copy_text(&h) {
                        eprintln!("overlay: error copiando color: {e}");
                        MessageBeep(MB_ICONHAND);
                    } else {
                        MessageBeep(MB_OK);
                    }
                }
                return 0;
            }

            let (dx, dy) = match vk {
                VK_LEFT => (-1, 0),
                VK_RIGHT => (1, 0),
                VK_UP => (0, -1),
                VK_DOWN => (0, 1),
                _ => (0, 0),
            };
            if dx != 0 || dy != 0 {
                let moved = {
                    let st = &mut *ptr;
                    if matches!(st.mode, Mode::Selected) && st.active_tool == Tool::None {
                        if let Some(s) = st.sel {
                            st.sel = Some(geom::move_within(s, dx, dy, st.bounds));
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                };
                if moved {
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
