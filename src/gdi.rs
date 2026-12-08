use std::ffi::c_void;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{LPARAM, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush, DeleteDC, DeleteObject,
    FillRect, GdiFlush, GetTextExtentPoint32W, SelectObject, SetBkMode, SetTextColor, TextOutW,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
    DEFAULT_QUALITY, DIB_RGB_COLORS, FF_DONTCARE, FW_NORMAL, HBITMAP, HDC, HFONT, HGDIOBJ,
    OUT_DEFAULT_PRECIS, TRANSPARENT,
};

use crate::image::Image;

#[inline]
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    ((b as u32) << 16) | ((g as u32) << 8) | (r as u32)
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn measure_text(hdc: HDC, font: HFONT, text: &str) -> (i32, i32) {
    let wtext: Vec<u16> = text.encode_utf16().collect();
    if wtext.is_empty() {
        return (0, 0);
    }
    unsafe {
        let old = SelectObject(hdc, font as HGDIOBJ);
        let mut sz: SIZE = std::mem::zeroed();
        GetTextExtentPoint32W(hdc, wtext.as_ptr(), wtext.len() as i32, &mut sz);
        SelectObject(hdc, old);
        (sz.cx, sz.cy)
    }
}

pub fn draw_label(hdc: HDC, font: HFONT, x: i32, y: i32, text: &str, bg: u32, fg: u32) -> (i32, i32) {
    let (tw, th) = measure_text(hdc, font, text);
    let pad_x = 6;
    let pad_y = 3;
    let bw = tw + pad_x * 2;
    let bh = th + pad_y * 2;
    let wtext: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let brush = CreateSolidBrush(bg);
        let rc = RECT {
            left: x,
            top: y,
            right: x + bw,
            bottom: y + bh,
        };
        FillRect(hdc, &rc, brush);
        DeleteObject(brush as HGDIOBJ);

        let old_font = SelectObject(hdc, font as HGDIOBJ);
        let old_bk = SetBkMode(hdc, TRANSPARENT as i32);
        let old_color = SetTextColor(hdc, fg);
        TextOutW(hdc, x + pad_x, y + pad_y, wtext.as_ptr(), wtext.len() as i32);
        SetTextColor(hdc, old_color);
        SetBkMode(hdc, old_bk);
        SelectObject(hdc, old_font);
    }
    (bw, bh)
}

/// Sign-extended X coordinate from LPARAM (supports negative multi-monitor coordinates).
#[inline]
pub fn lp_x(lp: LPARAM) -> i32 {
    ((lp as usize) & 0xFFFF) as u16 as i16 as i32
}

/// Sign-extended Y coordinate from LPARAM (supports negative multi-monitor coordinates).
#[inline]
pub fn lp_y(lp: LPARAM) -> i32 {
    (((lp as usize) >> 16) & 0xFFFF) as u16 as i16 as i32
}

#[inline]
pub fn wheel_delta(wp: usize) -> i32 {
    ((wp >> 16) & 0xFFFF) as u16 as i16 as i32
}

pub fn create_ui_font(height: i32) -> HFONT {
    let face = wide("Segoe UI");
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            FW_NORMAL as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            DEFAULT_QUALITY as u32,
            (DEFAULT_PITCH | FF_DONTCARE) as u32,
            face.as_ptr(),
        )
    }
}

pub struct MemBitmap {
    pub dc: HDC,
    pub bmp: HBITMAP,
    pub old: HGDIOBJ,
    pub bits: *mut u8,
    pub w: i32,
    pub h: i32,
}

impl MemBitmap {
    pub fn new(w: i32, h: i32) -> Option<Self> {
        if w <= 0 || h <= 0 {
            return None;
        }
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                eprintln!("MemBitmap: CreateCompatibleDC failed");
                return None;
            }
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h; // top-down DIB
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;

            let mut bits: *mut c_void = null_mut();
            let bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                eprintln!("MemBitmap: CreateDIBSection failed, err={}", windows_sys::Win32::Foundation::GetLastError());
                if !bmp.is_null() {
                    DeleteObject(bmp as HGDIOBJ);
                }
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bmp as HGDIOBJ);
            Some(Self {
                dc,
                bmp,
                old,
                bits: bits as *mut u8,
                w,
                h,
            })
        }
    }

    pub fn from_image(img: &Image) -> Option<Self> {
        let mem = Self::new(img.width as i32, img.height as i32)?;
        let len = (img.width as usize) * (img.height as usize) * 4;
        if img.bgra.len() >= len {
            unsafe {
                std::ptr::copy_nonoverlapping(img.bgra.as_ptr(), mem.bits, len);
            }
        }
        Some(mem)
    }

    pub fn to_image(&self) -> Image {
        let byte_len = (self.w.max(0) as usize) * (self.h.max(0) as usize) * 4;
        let mut bgra = vec![0u8; byte_len];
        unsafe {
            GdiFlush();
            if byte_len > 0 && !self.bits.is_null() {
                std::ptr::copy_nonoverlapping(self.bits, bgra.as_mut_ptr(), byte_len);
            }
        }
        for px in bgra.chunks_exact_mut(4) {
            px[3] = 255;
        }
        Image::new(self.w.max(0) as u32, self.h.max(0) as u32, bgra)
    }
}

impl Drop for MemBitmap {
    fn drop(&mut self) {
        unsafe {
            if !self.dc.is_null() {
                if !self.old.is_null() {
                    SelectObject(self.dc, self.old);
                }
                if !self.bmp.is_null() {
                    DeleteObject(self.bmp as HGDIOBJ);
                }
                DeleteDC(self.dc);
            }
        }
    }
}

#[inline]
pub fn pt_from_win(p: POINT) -> crate::geom::Point {
    crate::geom::Point::new(p.x, p.y)
}
