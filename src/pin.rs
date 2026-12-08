use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateSolidBrush, DeleteObject, EndPaint, FrameRect, GetMonitorInfoW,
    InvalidateRect, MonitorFromPoint, SetBrushOrgEx, SetStretchBltMode, StretchBlt, COLORONCOLOR,
    HALFTONE, HFONT, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_ADD, VK_CONTROL, VK_DOWN, VK_ESCAPE,
    VK_LEFT, VK_NUMPAD1, VK_OEM_MINUS, VK_OEM_PLUS, VK_RIGHT, VK_SHIFT, VK_SUBTRACT, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    GetClientRect, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, KillTimer,
    LoadCursorW, RegisterClassExW, SetCursor, SetForegroundWindow, SetLayeredWindowAttributes,
    SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TrackPopupMenu, CREATESTRUCTW,
    CS_DBLCLKS, GWLP_USERDATA, HTCLIENT, IDC_ARROW, IDC_SIZEALL, LWA_ALPHA, MB_ICONHAND,
    MF_SEPARATOR, MF_STRING, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SW_SHOW,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_ACTIVATE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WM_TIMER, WNDCLASSEXW,
    WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::gdi::{draw_label, lp_x, lp_y, rgb, wheel_delta, wide, MemBitmap};
use crate::geom::{self, Point};
use crate::image::Image;
use crate::{clip, save};

pub const CLASS_NAME: &str = "PrintshotPin";
const TIMER_LABEL: usize = 1;

const IDM_PIN_COPY: u32 = 1;
const IDM_PIN_SAVE: u32 = 2;
const IDM_PIN_RESET_ZOOM: u32 = 3;
const IDM_PIN_CLOSE: u32 = 4;
const IDM_PIN_CLOSE_ALL: u32 = 5;

struct PinState {
    img: Image,
    mem: MemBitmap,
    back: MemBitmap,
    font: HFONT,
    scale: f64,
    alpha: u8,
    drag: Option<(Point, Point)>, // (cursor_start_screen, win_start_screen)
    label: Option<String>,
}

impl Drop for PinState {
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

pub fn create(img: Image, screen_x: i32, screen_y: i32) {
    let w = (img.width as i32).max(1);
    let h = (img.height as i32).max(1);
    let Some(mem) = MemBitmap::from_image(&img) else {
        return;
    };
    let Some(back) = MemBitmap::new(w, h) else {
        return;
    };
    let font = crate::gdi::create_ui_font(-14);

    let state = Box::new(PinState {
        img,
        mem,
        back,
        font,
        scale: 1.0,
        alpha: 255,
        drag: None,
        label: None,
    });

    let cls = wide(CLASS_NAME);
    let title = wide("Printshot Pin");
    let raw_ptr = Box::into_raw(state);
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            screen_x,
            screen_y,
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

    crate::add_pin(hwnd);
    unsafe {
        SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
    }
}

/// Pins `img` centered on the cursor, clamped to the monitor work area.
pub fn create_at_cursor(img: Image) {
    let mut pt: POINT = unsafe { std::mem::zeroed() };
    unsafe {
        GetCursorPos(&mut pt);
    }
    let w = img.width as i32;
    let h = img.height as i32;
    let mut x = pt.x - w / 2;
    let mut y = pt.y - h / 2;

    unsafe {
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        if !hmon.is_null() {
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(hmon, &mut mi) != 0 {
                let work = mi.rcWork;
                let max_x = (work.right - w).max(work.left);
                let max_y = (work.bottom - h).max(work.top);
                x = x.clamp(work.left, max_x);
                y = y.clamp(work.top, max_y);
            }
        }
    }

    create(img, x, y);
}

fn apply_zoom(hwnd: HWND, st: &mut PinState, new_scale: f64, anchor_screen: Option<Point>) {
    let scale = new_scale.clamp(0.1, 10.0);
    let new_w = ((st.img.width as f64) * scale).round().max(10.0) as i32;
    let new_h = ((st.img.height as f64) * scale).round().max(10.0) as i32;

    let mut wr: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetWindowRect(hwnd, &mut wr);
    }
    let cur_w = wr.right - wr.left;
    let cur_h = wr.bottom - wr.top;
    let anchor = anchor_screen.unwrap_or(Point::new(wr.left + cur_w / 2, wr.top + cur_h / 2));
    let new_l = geom::zoom_anchor(wr.left, cur_w, anchor.x, new_w);
    let new_t = geom::zoom_anchor(wr.top, cur_h, anchor.y, new_h);

    st.scale = scale;
    st.label = Some(format!("{}%", (scale * 100.0).round() as i32));

    unsafe {
        SetTimer(hwnd, TIMER_LABEL, 800, None);
        SetWindowPos(
            hwnd,
            null_mut(),
            new_l,
            new_t,
            new_w,
            new_h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        InvalidateRect(hwnd, null(), 0);
    }
}

fn paint_pin(hwnd: HWND, st: &mut PinState) {
    let mut cr: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetClientRect(hwnd, &mut cr);
    }
    let cw = (cr.right - cr.left).max(1);
    let ch = (cr.bottom - cr.top).max(1);

    if st.back.w != cw || st.back.h != ch {
        if let Some(new_back) = MemBitmap::new(cw, ch) {
            st.back = new_back;
        }
    }

    let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    if hdc.is_null() {
        return;
    }

    let back = st.back.dc;
    unsafe {
        if st.scale < 1.0 {
            SetStretchBltMode(back, HALFTONE as i32);
            SetBrushOrgEx(back, 0, 0, null_mut());
        } else {
            SetStretchBltMode(back, COLORONCOLOR as i32);
        }
        StretchBlt(
            back,
            0,
            0,
            cw,
            ch,
            st.mem.dc,
            0,
            0,
            st.img.width as i32,
            st.img.height as i32,
            SRCCOPY,
        );

        let is_active = GetForegroundWindow() == hwnd;
        let border_color = if is_active {
            rgb(0, 174, 255)
        } else {
            rgb(110, 110, 120)
        };
        let border_brush = CreateSolidBrush(border_color);
        let rc = RECT {
            left: 0,
            top: 0,
            right: cw,
            bottom: ch,
        };
        FrameRect(back, &rc, border_brush);
        DeleteObject(border_brush as HGDIOBJ);
    }

    if let Some(ref text) = st.label {
        draw_label(
            back,
            st.font,
            6,
            6,
            text,
            rgb(20, 20, 24),
            rgb(255, 255, 255),
        );
    }

    unsafe {
        BitBlt(hdc, 0, 0, cw, ch, back, 0, 0, SRCCOPY);
        EndPaint(hwnd, &ps);
    }
}

fn show_context_menu(hwnd: HWND) -> u32 {
    unsafe {
        let hmenu = CreatePopupMenu();
        if hmenu.is_null() {
            return 0;
        }
        let s_copy = wide("Copiar (Ctrl+C)");
        let s_save = wide("Guardar (Ctrl+S)");
        let s_zoom = wide("Zoom 100% (1)");
        let s_close = wide("Cerrar (Esc)");
        let s_close_all = wide("Cerrar todas");

        AppendMenuW(hmenu, MF_STRING, IDM_PIN_COPY as usize, s_copy.as_ptr());
        AppendMenuW(hmenu, MF_STRING, IDM_PIN_SAVE as usize, s_save.as_ptr());
        AppendMenuW(
            hmenu,
            MF_STRING,
            IDM_PIN_RESET_ZOOM as usize,
            s_zoom.as_ptr(),
        );
        AppendMenuW(hmenu, MF_SEPARATOR, 0, null());
        AppendMenuW(hmenu, MF_STRING, IDM_PIN_CLOSE as usize, s_close.as_ptr());
        AppendMenuW(
            hmenu,
            MF_STRING,
            IDM_PIN_CLOSE_ALL as usize,
            s_close_all.as_ptr(),
        );

        let mut pt: POINT = std::mem::zeroed();
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            hmenu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(hmenu);
        cmd as u32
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

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PinState;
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
            crate::remove_pin(hwnd);
            0
        }
        WM_ACTIVATE => {
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_PAINT => {
            let st = &mut *ptr;
            paint_pin(hwnd, st);
            0
        }
        WM_SETCURSOR => {
            if ((lp as u32) & 0xFFFF) == HTCLIENT {
                let st = &*ptr;
                let id = if st.drag.is_some() {
                    IDC_SIZEALL
                } else {
                    IDC_ARROW
                };
                SetCursor(LoadCursorW(null_mut(), id));
                return 1;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_LBUTTONDOWN => {
            let mut cur: POINT = std::mem::zeroed();
            let mut wr: RECT = std::mem::zeroed();
            GetCursorPos(&mut cur);
            GetWindowRect(hwnd, &mut wr);
            {
                let st = &mut *ptr;
                st.drag = Some((Point::new(cur.x, cur.y), Point::new(wr.left, wr.top)));
            }
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);
            SetCapture(hwnd);
            0
        }
        WM_MOUSEMOVE => {
            let new_pos = {
                let st = &*ptr;
                st.drag.map(|(cur0, win0)| {
                    let mut cur: POINT = std::mem::zeroed();
                    GetCursorPos(&mut cur);
                    (win0.x + (cur.x - cur0.x), win0.y + (cur.y - cur0.y))
                })
            };
            if let Some((nx, ny)) = new_pos {
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    nx,
                    ny,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            0
        }
        WM_LBUTTONUP => {
            ReleaseCapture();
            {
                let st = &mut *ptr;
                st.drag = None;
            }
            0
        }
        WM_LBUTTONDBLCLK => {
            DestroyWindow(hwnd);
            0
        }
        WM_RBUTTONUP => {
            let cmd = show_context_menu(hwnd);
            match cmd {
                IDM_PIN_COPY => {
                    let img = (&*ptr).img.clone();
                    if let Err(e) = clip::copy_image(&img) {
                        eprintln!("pin: error copiando: {e}");
                        MessageBeep(MB_ICONHAND);
                    }
                }
                IDM_PIN_SAVE => {
                    let img = (&*ptr).img.clone();
                    if let Err(e) = save::save_png(&img) {
                        eprintln!("pin: error guardando PNG: {e}");
                        MessageBeep(MB_ICONHAND);
                    }
                }
                IDM_PIN_RESET_ZOOM => {
                    let st = &mut *ptr;
                    apply_zoom(hwnd, st, 1.0, None);
                }
                IDM_PIN_CLOSE => {
                    DestroyWindow(hwnd);
                }
                IDM_PIN_CLOSE_ALL => {
                    crate::close_all_pins();
                }
                _ => {}
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = wheel_delta(wp);
            if delta == 0 {
                return 0;
            }
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            if ctrl {
                let alpha = {
                    let st = &mut *ptr;
                    let step = if delta > 0 { 26i32 } else { -26i32 };
                    let a = ((st.alpha as i32) + step).clamp(25, 255) as u8;
                    st.alpha = a;
                    let pct = ((a as f64 / 255.0) * 100.0).round() as i32;
                    st.label = Some(format!("Opacidad {pct}%"));
                    a
                };
                SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
                SetTimer(hwnd, TIMER_LABEL, 800, None);
                InvalidateRect(hwnd, null(), 0);
            } else {
                let cursor = Point::new(lp_x(lp), lp_y(lp));
                let st = &mut *ptr;
                let factor = if delta > 0 { 1.1 } else { 1.0 / 1.1 };
                let target = st.scale * factor;
                apply_zoom(hwnd, st, target, Some(cursor));
            }
            0
        }
        WM_TIMER => {
            if wp == TIMER_LABEL {
                KillTimer(hwnd, TIMER_LABEL);
                {
                    let st = &mut *ptr;
                    st.label = None;
                }
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_KEYDOWN => {
            let vk = wp as u16;
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            let shift = GetKeyState(VK_SHIFT as i32) < 0;

            if vk == VK_ESCAPE {
                DestroyWindow(hwnd);
                return 0;
            }
            if ctrl && vk == b'C' as u16 {
                let img = (&*ptr).img.clone();
                if let Err(e) = clip::copy_image(&img) {
                    eprintln!("pin: error copiando: {e}");
                    MessageBeep(MB_ICONHAND);
                }
                return 0;
            }
            if ctrl && vk == b'S' as u16 {
                let img = (&*ptr).img.clone();
                if let Err(e) = save::save_png(&img) {
                    eprintln!("pin: error guardando PNG: {e}");
                    MessageBeep(MB_ICONHAND);
                }
                return 0;
            }
            if vk == b'1' as u16 || vk == VK_NUMPAD1 {
                let st = &mut *ptr;
                apply_zoom(hwnd, st, 1.0, None);
                return 0;
            }
            if vk == VK_OEM_PLUS || vk == VK_ADD {
                let st = &mut *ptr;
                let target = st.scale * 1.1;
                apply_zoom(hwnd, st, target, None);
                return 0;
            }
            if vk == VK_OEM_MINUS || vk == VK_SUBTRACT {
                let st = &mut *ptr;
                let target = st.scale / 1.1;
                apply_zoom(hwnd, st, target, None);
                return 0;
            }

            let step = if shift { 10 } else { 1 };
            let (dx, dy) = match vk {
                VK_LEFT => (-step, 0),
                VK_RIGHT => (step, 0),
                VK_UP => (0, -step),
                VK_DOWN => (0, step),
                _ => (0, 0),
            };
            if dx != 0 || dy != 0 {
                let mut wr: RECT = std::mem::zeroed();
                GetWindowRect(hwnd, &mut wr);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    wr.left + dx,
                    wr.top + dy,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
