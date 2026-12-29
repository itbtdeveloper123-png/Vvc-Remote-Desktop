use image::codecs::jpeg::JpegEncoder;
use image::ExtendedColorType;
use std::io::Cursor;
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC,
    HGDIOBJ, SRCCOPY,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

/// Fast FNV-1a sampled hash across the BGRA buffer to detect if the screen actually changed.
#[inline]
fn sample_frame_hash(bgra: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    let total_px = bgra.len() / 4;
    if total_px == 0 {
        return hash;
    }
    let step = (total_px / 2048).max(1) * 4;
    let mut i = 0usize;
    while i + 3 < bgra.len() {
        let px = u32::from_ne_bytes([bgra[i], bgra[i + 1], bgra[i + 2], 0]);
        hash ^= px as u64;
        hash = hash.wrapping_mul(0x100000001b3);
        i += step;
    }
    hash
}

/// High-performance Win32 GDI capturer that reuses DC, bitmap, and pixel buffers across frames.
/// Eliminates per-frame GDI handle creation and multi-megabyte heap allocations.
pub struct ScreenCapturer {
    hdc_screen: HDC,
    hdc_mem: HDC,
    hbm: HBITMAP,
    old_obj: HGDIOBJ,
    width: i32,
    height: i32,
    bgra: Vec<u8>,
    rgb: Vec<u8>,
    out_buf: Vec<u8>,
}

unsafe impl Send for ScreenCapturer {}

impl ScreenCapturer {
    pub fn new() -> Self {
        Self {
            hdc_screen: std::ptr::null_mut(),
            hdc_mem: std::ptr::null_mut(),
            hbm: std::ptr::null_mut(),
            old_obj: std::ptr::null_mut(),
            width: 0,
            height: 0,
            bgra: Vec::new(),
            rgb: Vec::new(),
            out_buf: Vec::with_capacity(128 * 1024),
        }
    }

    fn release_gdi(&mut self) {
        unsafe {
            if !self.hdc_mem.is_null() && !self.old_obj.is_null() {
                SelectObject(self.hdc_mem, self.old_obj);
                self.old_obj = std::ptr::null_mut();
            }
            if !self.hbm.is_null() {
                DeleteObject(self.hbm);
                self.hbm = std::ptr::null_mut();
            }
            if !self.hdc_mem.is_null() {
                DeleteDC(self.hdc_mem);
                self.hdc_mem = std::ptr::null_mut();
            }
            if !self.hdc_screen.is_null() {
                ReleaseDC(std::ptr::null_mut(), self.hdc_screen);
                self.hdc_screen = std::ptr::null_mut();
            }
        }
    }

    fn ensure_resources(&mut self, w: i32, h: i32) -> bool {
        if !self.hdc_mem.is_null() && self.width == w && self.height == h {
            return true;
        }
        self.release_gdi();
        unsafe {
            let hdc_screen = GetDC(std::ptr::null_mut());
            if hdc_screen.is_null() {
                return false;
            }
            let hdc_mem = CreateCompatibleDC(hdc_screen);
            if hdc_mem.is_null() {
                ReleaseDC(std::ptr::null_mut(), hdc_screen);
                return false;
            }
            let hbm = CreateCompatibleBitmap(hdc_screen, w, h);
            if hbm.is_null() {
                DeleteDC(hdc_mem);
                ReleaseDC(std::ptr::null_mut(), hdc_screen);
                return false;
            }
            let old_obj = SelectObject(hdc_mem, hbm);
            self.hdc_screen = hdc_screen;
            self.hdc_mem = hdc_mem;
            self.hbm = hbm;
            self.old_obj = old_obj;
            self.width = w;
            self.height = h;
            let needed = (w as usize) * (h as usize) * 4;
            if self.bgra.len() != needed {
                self.bgra.resize(needed, 0);
            }
            true
        }
    }

    /// Captures the primary screen, skipping unchanged frames via sampled hash.
    pub fn capture_if_changed(
        &mut self,
        max_width: u32,
        quality: u8,
        prev_hash: u64,
        force: bool,
    ) -> Option<(Vec<u8>, u64)> {
        unsafe {
            let src_w = GetSystemMetrics(SM_CXSCREEN);
            let src_h = GetSystemMetrics(SM_CYSCREEN);
            if src_w <= 0 || src_h <= 0 || !self.ensure_resources(src_w, src_h) {
                return None;
            }

            let ok = BitBlt(
                self.hdc_mem,
                0,
                0,
                src_w,
                src_h,
                self.hdc_screen,
                0,
                0,
                SRCCOPY,
            );
            if ok == 0 {
                // Display mode may have changed; reset GDI handles next call
                self.release_gdi();
                return None;
            }

            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: src_w,
                    biHeight: -src_h, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [std::mem::zeroed(); 1],
            };

            let lines = GetDIBits(
                self.hdc_mem,
                self.hbm,
                0,
                src_h as u32,
                self.bgra.as_mut_ptr() as *mut _,
                &mut bmi,
                DIB_RGB_COLORS,
            );
            if lines == 0 {
                return None;
            }
        }

        let hash = sample_frame_hash(&self.bgra);
        if !force && hash == prev_hash {
            return None;
        }

        let sw = self.width as usize;
        let sh = self.height as usize;

        let (out_w, out_h) = if max_width > 0 && (self.width as u32) > max_width {
            let w = max_width as usize;
            let h = ((sh as u64 * w as u64) / sw as u64).max(1) as usize;
            (w, h)
        } else {
            (sw, sh)
        };

        let rgb_len = out_w * out_h * 3;
        if self.rgb.len() != rgb_len {
            self.rgb.resize(rgb_len, 0);
        }

        if out_w == sw && out_h == sh {
            // Fast bounds-check-free BGRA -> RGB conversion (zero scaling overhead at native res)
            for (src, dst) in self
                .bgra
                .chunks_exact(4)
                .zip(self.rgb.chunks_exact_mut(3))
            {
                dst[0] = src[2];
                dst[1] = src[1];
                dst[2] = src[0];
            }
        } else {
            // Smooth bilinear downscale (only when display > max_width)
            let x_ratio = (sw as f32) / (out_w as f32);
            let y_ratio = (sh as f32) / (out_h as f32);
            let max_x = sw - 1;
            let max_y = sh - 1;

            for y in 0..out_h {
                let sy = (y as f32 + 0.5) * y_ratio - 0.5;
                let y0 = sy.clamp(0.0, max_y as f32) as usize;
                let y1 = (y0 + 1).min(max_y);
                let fy = (sy - y0 as f32).clamp(0.0, 1.0);
                let inv_fy = 1.0 - fy;
                let row0 = y0 * sw * 4;
                let row1 = y1 * sw * 4;
                let out_row = &mut self.rgb[y * out_w * 3..(y + 1) * out_w * 3];

                for x in 0..out_w {
                    let sx = (x as f32 + 0.5) * x_ratio - 0.5;
                    let x0 = sx.clamp(0.0, max_x as f32) as usize;
                    let x1 = (x0 + 1).min(max_x);
                    let fx = (sx - x0 as f32).clamp(0.0, 1.0);
                    let inv_fx = 1.0 - fx;

                    let w00 = inv_fx * inv_fy;
                    let w10 = fx * inv_fy;
                    let w01 = inv_fx * fy;
                    let w11 = fx * fy;

                    let i00 = row0 + x0 * 4;
                    let i10 = row0 + x1 * 4;
                    let i01 = row1 + x0 * 4;
                    let i11 = row1 + x1 * 4;

                    let r = self.bgra[i00 + 2] as f32 * w00
                        + self.bgra[i10 + 2] as f32 * w10
                        + self.bgra[i01 + 2] as f32 * w01
                        + self.bgra[i11 + 2] as f32 * w11;
                    let g = self.bgra[i00 + 1] as f32 * w00
                        + self.bgra[i10 + 1] as f32 * w10
                        + self.bgra[i01 + 1] as f32 * w01
                        + self.bgra[i11 + 1] as f32 * w11;
                    let b = self.bgra[i00] as f32 * w00
                        + self.bgra[i10] as f32 * w10
                        + self.bgra[i01] as f32 * w01
                        + self.bgra[i11] as f32 * w11;

                    let o = x * 3;
                    out_row[o] = r as u8;
                    out_row[o + 1] = g as u8;
                    out_row[o + 2] = b as u8;
                }
            }
        }

        // Write 1-byte frame header (0x01) + JPEG directly into reusable buffer
        self.out_buf.clear();
        self.out_buf.push(0x01);
        let mut cursor = Cursor::new(&mut self.out_buf);
        cursor.set_position(1);
        let mut encoder = JpegEncoder::new_with_quality(&mut cursor, quality.clamp(50, 95));
        encoder
            .encode(
                &self.rgb,
                out_w as u32,
                out_h as u32,
                ExtendedColorType::Rgb8,
            )
            .ok()?;

        Some((self.out_buf.clone(), hash))
    }
}

impl Drop for ScreenCapturer {
    fn drop(&mut self) {
        self.release_gdi();
    }
}
