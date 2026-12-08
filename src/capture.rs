use std::ptr::null_mut;

use windows_sys::Win32::Graphics::Gdi::{BitBlt, GdiFlush, GetDC, ReleaseDC, CAPTUREBLT, SRCCOPY};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

use crate::gdi::MemBitmap;
use crate::geom::{Point, Rect};
use crate::image::Image;

pub fn virtual_screen_rect() -> Rect {
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        Rect::new(x, y, x + w, y + h)
    }
}

pub fn capture_virtual_screen_result() -> Result<(Image, Point), u32> {
    let vr = virtual_screen_rect();
    let w = vr.width();
    let h = vr.height();
    if w <= 0 || h <= 0 {
        return Err(0);
    }

    let Some(mem) = MemBitmap::new(w, h) else {
        eprintln!("capture: MemBitmap::new({w}, {h}) failed");
        return Err(unsafe { windows_sys::Win32::Foundation::GetLastError() });
    };
    unsafe {
        let screen = GetDC(null_mut());
        if screen.is_null() {
            let err = windows_sys::Win32::Foundation::GetLastError();
            eprintln!("capture: GetDC(null) failed, err={err}");
            return Err(err);
        }
        let mut ok = BitBlt(mem.dc, 0, 0, w, h, screen, vr.l, vr.t, SRCCOPY | CAPTUREBLT);
        let mut err = windows_sys::Win32::Foundation::GetLastError();
        if ok == 0 {
            ok = BitBlt(mem.dc, 0, 0, w, h, screen, vr.l, vr.t, SRCCOPY);
            err = windows_sys::Win32::Foundation::GetLastError();
        }
        GdiFlush();
        ReleaseDC(null_mut(), screen);
        if ok == 0 {
            eprintln!("capture: BitBlt failed (ok=0), err={err}");
            return Err(err);
        }

        let byte_len = (w as usize) * (h as usize) * 4;
        let mut bgra = vec![0u8; byte_len];
        std::ptr::copy_nonoverlapping(mem.bits, bgra.as_mut_ptr(), byte_len);
        for px in bgra.chunks_exact_mut(4) {
            px[3] = 255;
        }
        Ok((Image::new(w as u32, h as u32, bgra), Point::new(vr.l, vr.t)))
    }
}

pub fn capture_virtual_screen() -> Option<(Image, Point)> {
    capture_virtual_screen_result().ok()
}
