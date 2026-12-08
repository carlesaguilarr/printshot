use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Once;

use windows_sys::Win32::Graphics::Gdi::HDC;
use windows_sys::Win32::Graphics::GdiPlus::{
    CombineModeReplace, DashCapFlat, FillModeAlternate, FillModeWinding, FontStyleBold,
    FontStyleRegular, GdipAddPathArc, GdipClosePathFigure, GdipCreateFont,
    GdipCreateFontFamilyFromName, GdipCreateFromHDC, GdipCreatePath, GdipCreatePen1,
    GdipCreateSolidFill, GdipCreateStringFormat, GdipDeleteBrush, GdipDeleteFont,
    GdipDeleteFontFamily, GdipDeleteGraphics, GdipDeletePath, GdipDeletePen,
    GdipDeleteStringFormat, GdipDrawEllipse, GdipDrawLine, GdipDrawLines, GdipDrawPath,
    GdipDrawRectangle, GdipDrawString, GdipFillEllipse, GdipFillPath, GdipFillPolygon,
    GdipFillRectangle, GdipMeasureString, GdipSetClipRectI, GdipSetPenLineCap197819,
    GdipSetPenLineJoin, GdipSetSmoothingMode, GdipSetStringFormatAlign,
    GdipSetStringFormatLineAlign, GdipSetTextRenderingHint, GdiplusShutdown, GdiplusStartup,
    GdiplusStartupInput, GpBrush, GpFont, GpFontFamily, GpGraphics, GpPath, GpPen, GpSolidFill,
    GpStringFormat, LineCapRound, LineJoinRound, PointF, RectF, SmoothingModeAntiAlias,
    StringAlignmentCenter, StringAlignmentNear, TextRenderingHintAntiAliasGridFit, UnitPixel,
};

use crate::gdi::wide;
use crate::geom::Rect;

static INIT: Once = Once::new();
static STARTED: AtomicBool = AtomicBool::new(false);
static TOKEN: AtomicUsize = AtomicUsize::new(0);

pub fn ensure_started() {
    INIT.call_once(|| unsafe {
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: 0,
            SuppressExternalCodecs: 0,
        };
        let mut token: usize = 0;
        let status = GdiplusStartup(&mut token, &input, null_mut());
        if status == 0 {
            TOKEN.store(token, Ordering::SeqCst);
            STARTED.store(true, Ordering::SeqCst);
        } else {
            eprintln!("GdiplusStartup failed with status {status}");
        }
    });
}

pub fn shutdown() {
    if STARTED.swap(false, Ordering::SeqCst) {
        let token = TOKEN.swap(0, Ordering::SeqCst);
        if token != 0 {
            unsafe {
                GdiplusShutdown(token);
            }
        }
    }
}

pub struct Graphics {
    raw: *mut GpGraphics,
}

impl Graphics {
    pub fn from_hdc(hdc: HDC) -> Option<Self> {
        ensure_started();
        if hdc.is_null() {
            return None;
        }
        unsafe {
            let mut gp: *mut GpGraphics = null_mut();
            if GdipCreateFromHDC(hdc, &mut gp) != 0 || gp.is_null() {
                return None;
            }
            GdipSetSmoothingMode(gp, SmoothingModeAntiAlias);
            GdipSetTextRenderingHint(gp, TextRenderingHintAntiAliasGridFit);
            Some(Self { raw: gp })
        }
    }

    pub fn set_clip(&self, rect: Rect) {
        unsafe {
            GdipSetClipRectI(
                self.raw,
                rect.l,
                rect.t,
                rect.width(),
                rect.height(),
                CombineModeReplace,
            );
        }
    }

    pub fn draw_rect(&self, x: f32, y: f32, w: f32, h: f32, width: f32, argb: u32) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        unsafe {
            if let Some(pen) = PenGuard::new(argb, width) {
                GdipDrawRectangle(self.raw, pen.0, x, y, w, h);
            }
        }
    }

    pub fn fill_rect(&self, x: f32, y: f32, w: f32, h: f32, argb: u32) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        unsafe {
            if let Some(brush) = BrushGuard::new(argb) {
                GdipFillRectangle(self.raw, brush.0 as *mut GpBrush, x, y, w, h);
            }
        }
    }

    pub fn draw_rounded_rect(&self, x: f32, y: f32, w: f32, h: f32, radius: f32, width: f32, argb: u32) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        unsafe {
            if let (Some(path), Some(pen)) = (build_rounded_path(x, y, w, h, radius), PenGuard::new(argb, width)) {
                GdipDrawPath(self.raw, pen.0, path.0);
            }
        }
    }

    pub fn fill_rounded_rect(&self, x: f32, y: f32, w: f32, h: f32, radius: f32, argb: u32) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        unsafe {
            if let (Some(path), Some(brush)) = (build_rounded_path(x, y, w, h, radius), BrushGuard::new(argb)) {
                GdipFillPath(self.raw, brush.0 as *mut GpBrush, path.0);
            }
        }
    }

    pub fn draw_ellipse(&self, x: f32, y: f32, w: f32, h: f32, width: f32, argb: u32) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        unsafe {
            if let Some(pen) = PenGuard::new(argb, width) {
                GdipDrawEllipse(self.raw, pen.0, x, y, w, h);
            }
        }
    }

    pub fn fill_ellipse(&self, x: f32, y: f32, w: f32, h: f32, argb: u32) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        unsafe {
            if let Some(brush) = BrushGuard::new(argb) {
                GdipFillEllipse(self.raw, brush.0 as *mut GpBrush, x, y, w, h);
            }
        }
    }

    pub fn draw_line(&self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, argb: u32) {
        unsafe {
            if let Some(pen) = PenGuard::new(argb, width) {
                GdipDrawLine(self.raw, pen.0, x1, y1, x2, y2);
            }
        }
    }

    pub fn draw_polyline(&self, pts: &[PointF], width: f32, argb: u32) {
        if pts.is_empty() {
            return;
        }
        if pts.len() == 1 {
            let r = (width * 0.5).max(1.0);
            self.fill_ellipse(pts[0].X - r, pts[0].Y - r, r * 2.0, r * 2.0, argb);
            return;
        }
        unsafe {
            if let Some(pen) = PenGuard::new(argb, width) {
                GdipDrawLines(self.raw, pen.0, pts.as_ptr(), pts.len() as i32);
            }
        }
    }

    pub fn fill_polygon(&self, pts: &[PointF], argb: u32) {
        if pts.len() < 3 {
            return;
        }
        unsafe {
            if let Some(brush) = BrushGuard::new(argb) {
                GdipFillPolygon(
                    self.raw,
                    brush.0 as *mut GpBrush,
                    pts.as_ptr(),
                    pts.len() as i32,
                    FillModeWinding,
                );
            }
        }
    }

    pub fn draw_text_centered(&self, rect: RectF, text: &str, size: f32, bold: bool, argb: u32) {
        if text.is_empty() {
            return;
        }
        let wtext: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let Some(font) = FontGuard::new(size, bold) else {
                return;
            };
            let Some(fmt) = StringFormatGuard::new(true) else {
                return;
            };
            let Some(brush) = BrushGuard::new(argb) else {
                return;
            };
            GdipDrawString(
                self.raw,
                wtext.as_ptr(),
                wtext.len() as i32,
                font.0,
                &rect,
                fmt.0,
                brush.0 as *const GpBrush,
            );
        }
    }

    pub fn draw_text_top_left(&self, x: f32, y: f32, text: &str, size: f32, bold: bool, argb: u32) {
        if text.is_empty() {
            return;
        }
        let wtext: Vec<u16> = text.encode_utf16().collect();
        let rect = RectF {
            X: x,
            Y: y,
            Width: 0.0,
            Height: 0.0,
        };
        unsafe {
            let Some(font) = FontGuard::new(size, bold) else {
                return;
            };
            let Some(fmt) = StringFormatGuard::new(false) else {
                return;
            };
            let Some(brush) = BrushGuard::new(argb) else {
                return;
            };
            GdipDrawString(
                self.raw,
                wtext.as_ptr(),
                wtext.len() as i32,
                font.0,
                &rect,
                fmt.0,
                brush.0 as *const GpBrush,
            );
        }
    }

    pub fn measure_text(&self, text: &str, size: f32, bold: bool) -> (f32, f32) {
        if text.is_empty() {
            return (0.0, size * 1.25);
        }
        let wtext: Vec<u16> = text.encode_utf16().collect();
        let layout = RectF {
            X: 0.0,
            Y: 0.0,
            Width: 0.0,
            Height: 0.0,
        };
        let mut bbox = RectF {
            X: 0.0,
            Y: 0.0,
            Width: 0.0,
            Height: 0.0,
        };
        unsafe {
            let Some(font) = FontGuard::new(size, bold) else {
                return (0.0, size * 1.25);
            };
            let Some(fmt) = StringFormatGuard::new(false) else {
                return (0.0, size * 1.25);
            };
            GdipMeasureString(
                self.raw,
                wtext.as_ptr(),
                wtext.len() as i32,
                font.0,
                &layout,
                fmt.0,
                &mut bbox,
                null_mut(),
                null_mut(),
            );
        }
        (bbox.Width.max(2.0), bbox.Height.max(size * 1.2))
    }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe {
                GdipDeleteGraphics(self.raw);
            }
        }
    }
}

struct PenGuard(*mut GpPen);

impl PenGuard {
    unsafe fn new(argb: u32, width: f32) -> Option<Self> {
        let mut pen: *mut GpPen = null_mut();
        if GdipCreatePen1(argb, width.max(0.5), UnitPixel, &mut pen) == 0 && !pen.is_null() {
            GdipSetPenLineCap197819(pen, LineCapRound, LineCapRound, DashCapFlat);
            GdipSetPenLineJoin(pen, LineJoinRound);
            Some(Self(pen))
        } else {
            None
        }
    }
}

impl Drop for PenGuard {
    fn drop(&mut self) {
        unsafe {
            GdipDeletePen(self.0);
        }
    }
}

struct BrushGuard(*mut GpSolidFill);

impl BrushGuard {
    unsafe fn new(argb: u32) -> Option<Self> {
        let mut brush: *mut GpSolidFill = null_mut();
        if GdipCreateSolidFill(argb, &mut brush) == 0 && !brush.is_null() {
            Some(Self(brush))
        } else {
            None
        }
    }
}

impl Drop for BrushGuard {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteBrush(self.0 as *mut GpBrush);
        }
    }
}

struct PathGuard(*mut GpPath);

impl Drop for PathGuard {
    fn drop(&mut self) {
        unsafe {
            GdipDeletePath(self.0);
        }
    }
}

unsafe fn build_rounded_path(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<PathGuard> {
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    let mut path: *mut GpPath = null_mut();
    if GdipCreatePath(FillModeAlternate, &mut path) != 0 || path.is_null() {
        return None;
    }
    let guard = PathGuard(path);
    if r < 0.5 {
        windows_sys::Win32::Graphics::GdiPlus::GdipAddPathLine(path, x, y, x + w, y);
        windows_sys::Win32::Graphics::GdiPlus::GdipAddPathLine(path, x + w, y, x + w, y + h);
        windows_sys::Win32::Graphics::GdiPlus::GdipAddPathLine(path, x + w, y + h, x, y + h);
        GdipClosePathFigure(path);
        return Some(guard);
    }
    let d = r * 2.0;
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    Some(guard)
}

struct FontGuard(*mut GpFont, *mut GpFontFamily);

impl FontGuard {
    unsafe fn new(size: f32, bold: bool) -> Option<Self> {
        let face = wide("Segoe UI");
        let mut fam: *mut GpFontFamily = null_mut();
        if GdipCreateFontFamilyFromName(face.as_ptr(), null_mut(), &mut fam) != 0 || fam.is_null() {
            let fallback = wide("Arial");
            if GdipCreateFontFamilyFromName(fallback.as_ptr(), null_mut(), &mut fam) != 0
                || fam.is_null()
            {
                return None;
            }
        }
        let style = if bold { FontStyleBold } else { FontStyleRegular };
        let mut font: *mut GpFont = null_mut();
        if GdipCreateFont(fam, size.max(6.0), style, UnitPixel, &mut font) != 0 || font.is_null() {
            GdipDeleteFontFamily(fam);
            return None;
        }
        Some(Self(font, fam))
    }
}

impl Drop for FontGuard {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteFont(self.0);
            GdipDeleteFontFamily(self.1);
        }
    }
}

struct StringFormatGuard(*mut GpStringFormat);

impl StringFormatGuard {
    unsafe fn new(centered: bool) -> Option<Self> {
        let mut fmt: *mut GpStringFormat = null_mut();
        if GdipCreateStringFormat(0, 0, &mut fmt) != 0 || fmt.is_null() {
            return None;
        }
        let align = if centered {
            StringAlignmentCenter
        } else {
            StringAlignmentNear
        };
        GdipSetStringFormatAlign(fmt, align);
        GdipSetStringFormatLineAlign(fmt, align);
        Some(Self(fmt))
    }
}

impl Drop for StringFormatGuard {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteStringFormat(self.0);
        }
    }
}
