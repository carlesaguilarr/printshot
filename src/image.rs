/// Top-down 32bpp BGRA image (4 bytes per pixel).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl Image {
    pub fn new(width: u32, height: u32, bgra: Vec<u8>) -> Self {
        debug_assert_eq!(bgra.len(), (width as usize) * (height as usize) * 4);
        Self { width, height, bgra }
    }

    pub fn crop(&self, x: i32, y: i32, w: i32, h: i32) -> Option<Self> {
        if w <= 0 || h <= 0 || self.width == 0 || self.height == 0 {
            return None;
        }
        let img_w = self.width as i32;
        let img_h = self.height as i32;
        let x0 = x.clamp(0, img_w);
        let y0 = y.clamp(0, img_h);
        let x1 = (x + w).clamp(0, img_w);
        let y1 = (y + h).clamp(0, img_h);
        let cw = x1 - x0;
        let ch = y1 - y0;
        if cw <= 0 || ch <= 0 {
            return None;
        }
        let mut out = vec![0u8; (cw as usize) * (ch as usize) * 4];
        let src_stride = (self.width as usize) * 4;
        let dst_stride = (cw as usize) * 4;
        for row in 0..(ch as usize) {
            let src_off = ((y0 as usize) + row) * src_stride + (x0 as usize) * 4;
            let dst_off = row * dst_stride;
            out[dst_off..dst_off + dst_stride]
                .copy_from_slice(&self.bgra[src_off..src_off + dst_stride]);
        }
        Some(Self {
            width: cw as u32,
            height: ch as u32,
            bgra: out,
        })
    }

    pub fn to_rgba(&self) -> Vec<u8> {
        let mut out = vec![0u8; self.bgra.len()];
        for (src, dst) in self.bgra.chunks_exact(4).zip(out.chunks_exact_mut(4)) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = src[3];
        }
        out
    }

    pub fn from_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<Self> {
        let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
        if rgba.len() != expected || width == 0 || height == 0 {
            return None;
        }
        let mut bgra = vec![0u8; expected];
        for (src, dst) in rgba.chunks_exact(4).zip(bgra.chunks_exact_mut(4)) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = 255;
        }
        Some(Self { width, height, bgra })
    }

    pub fn pixel(&self, x: i32, y: i32) -> Option<(u8, u8, u8)> {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return None;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        let b = self.bgra[idx];
        let g = self.bgra[idx + 1];
        let r = self.bgra[idx + 2];
        Some((r, g, b))
    }

    pub fn dimmed(&self, factor: f32) -> Self {
        let mut out = self.bgra.clone();
        let f = factor.clamp(0.0, 1.0);
        for px in out.chunks_exact_mut(4) {
            px[0] = ((px[0] as f32) * f) as u8;
            px[1] = ((px[1] as f32) * f) as u8;
            px[2] = ((px[2] as f32) * f) as u8;
            px[3] = 255;
        }
        Self {
            width: self.width,
            height: self.height,
            bgra: out,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba_roundtrip_and_pixel() {
        let rgba = vec![
            10, 20, 30, 255, // (0,0)
            40, 50, 60, 128, // (1,0)
            70, 80, 90, 255, // (0,1)
            100, 110, 120, 255, // (1,1)
        ];
        let img = Image::from_rgba(2, 2, &rgba).expect("valid rgba");
        assert_eq!(img.pixel(0, 0), Some((10, 20, 30)));
        assert_eq!(img.pixel(1, 0), Some((40, 50, 60)));
        assert_eq!(img.pixel(0, 1), Some((70, 80, 90)));
        assert_eq!(img.pixel(2, 0), None);

        let rt = img.to_rgba();
        assert_eq!(rt[0..4], [10, 20, 30, 255]);
        assert_eq!(rt[4..8], [40, 50, 60, 255]);
    }

    #[test]
    fn crop_clamps_to_bounds() {
        let mut rgba = Vec::new();
        for y in 0..4u8 {
            for x in 0..4u8 {
                rgba.extend_from_slice(&[x * 10, y * 10, 5, 255]);
            }
        }
        let img = Image::from_rgba(4, 4, &rgba).unwrap();
        let cropped = img.crop(-1, 1, 3, 10).unwrap();
        assert_eq!(cropped.width, 2);
        assert_eq!(cropped.height, 3);
        assert_eq!(cropped.pixel(0, 0), Some((0, 10, 5)));
        assert_eq!(cropped.pixel(1, 2), Some((10, 30, 5)));
        assert!(img.crop(10, 10, 2, 2).is_none());
    }
}
