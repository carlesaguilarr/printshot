use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreatePen, CreateSolidBrush, DeleteObject, EndPaint, FillRect, FrameRect,
    GetStockObject, InvalidateRect, Rectangle, SelectObject, SetStretchBltMode, StretchBlt,
    COLORONCOLOR, HFONT, HGDIOBJ, NULL_BRUSH, PAINTSTRUCT, PS_SOLID, SRCCOPY,
};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LEFT,
    VK_RETURN, VK_RIGHT, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetWindowLongPtrW, LoadCursorW,
    RegisterClassExW, SetCursor, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, CREATESTRUCTW,
    CS_DBLCLKS, GWLP_USERDATA, HTCLIENT, IDC_CROSS, IDC_SIZEALL, IDC_SIZENESW, IDC_SIZENS,
    IDC_SIZENWSE, IDC_SIZEWE, MB_ICONHAND, MB_OK, SW_SHOW, WM_DESTROY, WM_DPICHANGED,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WNDCLASSEXW,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::gdi::{draw_label, lp_x, lp_y, pt_from_win, rgb, wheel_delta, wide, MemBitmap};
use crate::geom::{self, Handle, Point, Rect};
use crate::image::Image;
use crate::snap::SnapTree;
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
}

impl OverlayState {
    fn active_rect(&self) -> Option<Rect> {
        match self.mode {
            Mode::Hover | Mode::Pressing { .. } => self.chain.get(self.level).copied(),
            Mode::Dragging { .. } | Mode::Selected | Mode::Moving { .. } | Mode::Resizing { .. } => {
                self.sel
            }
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

fn finish(hwnd: HWND, action: FinishAction) {
    let extracted: Option<(Image, Point)> = unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OverlayState;
        if ptr.is_null() {
            None
        } else {
            let st = &*ptr;
            st.active_rect().and_then(|r| {
                st.img
                    .crop(r.l, r.t, r.width(), r.height())
                    .map(|cropped| (cropped, Point::new(st.origin.x + r.l, st.origin.y + r.t)))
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

fn paint_overlay(hwnd: HWND, st: &OverlayState) {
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

                let accent = rgb(0, 174, 255);
                let pen = CreatePen(PS_SOLID as i32, 2, accent);
                let old_pen = SelectObject(back, pen as HGDIOBJ);
                let old_brush = SelectObject(back, GetStockObject(NULL_BRUSH as i32));
                Rectangle(back, r.l, r.t, r.r, r.b);
                SelectObject(back, old_brush);
                SelectObject(back, old_pen);
                DeleteObject(pen as HGDIOBJ);

                if matches!(
                    st.mode,
                    Mode::Selected | Mode::Moving { .. } | Mode::Resizing { .. }
                ) {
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

    if matches!(
        st.mode,
        Mode::Hover | Mode::Pressing { .. } | Mode::Dragging { .. } | Mode::Resizing { .. }
    ) {
        draw_magnifier(st, back, w, h);
    }

    unsafe {
        BitBlt(hdc, 0, 0, w, h, back, 0, 0, SRCCOPY);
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

fn handle_move(st: &mut OverlayState, pt: Point) {
    st.cursor = pt;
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
        Mode::Selected => {}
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
            let st = &*ptr;
            paint_overlay(hwnd, st);
            0
        }
        WM_SETCURSOR => {
            if ((lp as u32) & 0xFFFF) == HTCLIENT {
                let st = &*ptr;
                let id = match st.mode {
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
                };
                SetCursor(LoadCursorW(null_mut(), id));
                return 1;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_MOUSEMOVE => {
            let pt = Point::new(lp_x(lp), lp_y(lp));
            {
                let st = &mut *ptr;
                handle_move(st, pt);
            }
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_LBUTTONDOWN => {
            let pt = Point::new(lp_x(lp), lp_y(lp));
            {
                let st = &mut *ptr;
                st.cursor = pt;
                match st.mode {
                    Mode::Hover => {
                        st.mode = Mode::Pressing { start: pt };
                    }
                    Mode::Selected => match st.sel {
                        Some(s) => match geom::hit_handle(s, pt, 6) {
                            Handle::Inside => {
                                st.mode = Mode::Moving {
                                    grab: (pt.x - s.l, pt.y - s.t),
                                };
                            }
                            Handle::Outside => {
                                st.mode = Mode::Pressing { start: pt };
                            }
                            h => {
                                st.mode = Mode::Resizing { handle: h, base: s };
                            }
                        },
                        None => st.mode = Mode::Pressing { start: pt },
                    },
                    _ => {}
                }
            }
            SetCapture(hwnd);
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
                    _ => {}
                }
            }
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_LBUTTONDBLCLK => {
            let pt = Point::new(lp_x(lp), lp_y(lp));
            let inside = {
                let st = &*ptr;
                matches!(st.mode, Mode::Selected) && st.sel.map_or(false, |r| r.contains(pt))
            };
            if inside {
                finish(hwnd, FinishAction::Copy);
            }
            0
        }
        WM_RBUTTONUP => {
            let had_sel = {
                let st = &mut *ptr;
                if matches!(st.mode, Mode::Selected) || st.sel.is_some() {
                    st.sel = None;
                    st.mode = Mode::Hover;
                    let mut gp: POINT = std::mem::zeroed();
                    GetCursorPos(&mut gp);
                    let pt = Point::new(pt_from_win(gp).x - st.origin.x, pt_from_win(gp).y - st.origin.y);
                    handle_move(st, pt);
                    true
                } else {
                    false
                }
            };
            if had_sel {
                InvalidateRect(hwnd, null(), 0);
            } else {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let changed = {
                let st = &mut *ptr;
                if matches!(st.mode, Mode::Hover) && !st.chain.is_empty() {
                    let delta = wheel_delta(wp);
                    if delta > 0 {
                        st.level = st.level.saturating_sub(1);
                    } else if delta < 0 {
                        st.level = (st.level + 1).min(st.chain.len() - 1);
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
        WM_KEYDOWN => {
            let vk = wp as u16;
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            if vk == VK_ESCAPE {
                DestroyWindow(hwnd);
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
                    if matches!(st.mode, Mode::Selected) {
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
