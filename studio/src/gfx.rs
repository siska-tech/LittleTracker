//! Drawing into one horizontal band of the 320 x 320 RGB565 screen. The
//! UI paints the whole screen once per band; every primitive clips to the
//! band, so a band costs only the primitives that touch it.
use crate::font::{Face, SMALL};

pub const W: i32 = 320;
pub const H: i32 = 320;

/// RGB565 from 8-bit components.
pub const fn rgb(r: u8, g: u8, b: u8) -> u16 {
    ((r as u16 >> 3) << 11) | ((g as u16 >> 2) << 5) | (b as u16 >> 3)
}

pub struct Band<'a> {
    /// First screen row in the band.
    pub y0: i32,
    pub rows: i32,
    /// `rows * W` pixels, row-major.
    pub px: &'a mut [u16],
}

impl<'a> Band<'a> {
    pub fn new(y0: i32, px: &'a mut [u16]) -> Self {
        let rows = (px.len() as i32 / W).min(H - y0).max(0);
        Self { y0, rows, px }
    }

    #[inline]
    pub fn touches(&self, y: i32, h: i32) -> bool {
        y < self.y0 + self.rows && y + h > self.y0
    }

    pub fn clear(&mut self, c: u16) {
        self.px.fill(c);
    }

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: u16) {
        let x0 = x.max(0);
        let x1 = (x + w).min(W);
        let y0 = y.max(self.y0);
        let y1 = (y + h).min(self.y0 + self.rows);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for yy in y0..y1 {
            let base = ((yy - self.y0) * W) as usize;
            self.px[base + x0 as usize..base + x1 as usize].fill(c);
        }
    }

    #[inline]
    pub fn pixel(&mut self, x: i32, y: i32, c: u16) {
        if (0..W).contains(&x) && y >= self.y0 && y < self.y0 + self.rows {
            self.px[((y - self.y0) * W + x) as usize] = c;
        }
    }

    pub fn hline(&mut self, x: i32, y: i32, w: i32, c: u16) {
        self.fill(x, y, w, 1, c);
    }

    pub fn vline(&mut self, x: i32, y: i32, h: i32, c: u16) {
        self.fill(x, y, 1, h, c);
    }

    pub fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, c: u16) {
        self.hline(x, y, w, c);
        self.hline(x, y + h - 1, w, c);
        self.vline(x, y, h, c);
        self.vline(x + w - 1, y, h, c);
    }

    /// Bresenham line (scopes, envelope and macro graphs).
    pub fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: u16) {
        if !self.touches(y0.min(y1), (y0 - y1).abs() + 1) {
            return;
        }
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
        let (mut x, mut y, mut err) = (x0, y0, dx + dy);
        loop {
            self.pixel(x, y, c);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    /// One 6 x 8 cell of the small font; returns the next x.
    pub fn glyph6(&mut self, x: i32, y: i32, ch: u8, fg: u16) -> i32 {
        if self.touches(y, 8) {
            let g = SMALL.glyph(ch);
            for (r, bits) in g.iter().enumerate() {
                let yy = y + r as i32;
                if yy < self.y0 || yy >= self.y0 + self.rows {
                    continue;
                }
                let mut b = *bits;
                let mut xx = x;
                while b != 0 {
                    if b & 1 != 0 {
                        self.pixel(xx, yy, fg);
                    }
                    b >>= 1;
                    xx += 1;
                }
            }
        }
        x + 6
    }

    /// ASCII text in the small font; returns the end x.
    pub fn text6(&mut self, x: i32, y: i32, s: &str, fg: u16) -> i32 {
        if !self.touches(y, 8) {
            return x + 6 * s.len() as i32;
        }
        let mut x = x;
        for b in s.bytes() {
            x = self.glyph6(x, y, b, fg);
        }
        x
    }

    /// Bytes in the small font (hex digits, note names).
    pub fn bytes6(&mut self, x: i32, y: i32, s: &[u8], fg: u16) -> i32 {
        let mut x = x;
        for &b in s {
            x = self.glyph6(x, y, b, fg);
        }
        x
    }

    /// UI text in the 8 x 16 face (any script the face covers); falls back
    /// to the small font. Returns the end x.
    pub fn text16(&mut self, face: &Face<'_>, x: i32, y: i32, s: &str, fg: u16) -> i32 {
        if !self.touches(y, 16) {
            return x + face.width(s);
        }
        let mut x = x;
        for ch in s.chars() {
            match face.glyph(ch) {
                Some((bits, wide)) => {
                    let w = if wide { 16 } else { 8 };
                    for r in 0..16 {
                        let yy = y + r as i32;
                        if yy < self.y0 || yy >= self.y0 + self.rows {
                            continue;
                        }
                        let row = u16::from_be_bytes([bits[2 * r], bits[2 * r + 1]]);
                        for c in 0..w {
                            if row & (0x8000 >> c) != 0 {
                                self.pixel(x + c, yy, fg);
                            }
                        }
                    }
                    x += w;
                }
                None => {
                    let b = if ch.is_ascii() { ch as u8 } else { b'?' };
                    self.glyph6(x + 1, y + 4, b, fg);
                    x += if crate::font::is_wide(ch) { 16 } else { 8 };
                }
            }
        }
        x
    }
}

/// Lighten (amount > 0) or darken a colour, for bars and highlights.
pub fn mix(a: u16, b: u16, t: u8) -> u16 {
    let t = t as u32;
    let ch = |c: u16, sh: u32, mask: u32| -> u32 {
        let x = (c as u32 >> sh) & mask;
        x
    };
    let blend = |sh: u32, mask: u32| -> u16 {
        let x = ch(a, sh, mask);
        let y = ch(b, sh, mask);
        (((x * (255 - t) + y * t) / 255) << sh) as u16
    };
    blend(11, 31) | blend(5, 63) | blend(0, 31)
}
