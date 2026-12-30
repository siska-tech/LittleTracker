//! Fonts: the PicoCalc terminal 6 x 8 font for dense tables (ASCII), and an
//! LDF1 8 x 16 face (the system `/assets/face.ldf`, mapped read-only) for UI
//! text in English, Japanese and Vietnamese.

/// 96 glyphs (0x20..0x7f), 8 bytes each, bit 0 = leftmost pixel.
pub struct Small(&'static [u8; 768]);

pub static SMALL: Small = Small(include_bytes!("font6x8.bin"));

impl Small {
    pub fn glyph(&self, ch: u8) -> &[u8] {
        let i = if (0x20..0x80).contains(&ch) { (ch - 0x20) as usize } else { b'?' as usize - 0x20 };
        &self.0[i * 8..i * 8 + 8]
    }
}

/// Characters drawn two cells wide (CJK and full-width forms).
pub fn is_wide(c: char) -> bool {
    matches!(c as u32,
        0x1100..=0x115F | 0x2E80..=0x303E | 0x3041..=0x33FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF |
        0xA000..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 |
        0xFFE0..=0xFFE6)
}

const HEADER: usize = 24;
const RECORD: usize = 36;

/// A borrowed LDF1 face (header + sorted 36-byte records: scalar u32 LE,
/// 16 rows of u16 BE bitmap, MSB = leftmost pixel).
#[derive(Clone, Copy)]
pub struct Face<'a> {
    records: &'a [u8],
    count: usize,
}

impl<'a> Face<'a> {
    /// No face: every character uses the small font.
    pub const NONE: Face<'static> = Face { records: &[], count: 0 };

    pub fn open(bytes: &'a [u8]) -> Option<Self> {
        if bytes.len() < HEADER || &bytes[..6] != b"LDF1\x01\x00" || bytes[6] != 8 || bytes[7] != 16 {
            return None;
        }
        let count = u32::from_le_bytes(bytes[12..16].try_into().ok()?) as usize;
        let records = bytes.get(HEADER..HEADER + count * RECORD)?;
        Some(Self { records, count })
    }

    pub fn is_some(&self) -> bool {
        self.count != 0
    }

    /// Bitmap and width class of `c`.
    pub fn glyph(&self, c: char) -> Option<(&'a [u8], bool)> {
        let key = c as u32;
        let (mut lo, mut hi) = (0usize, self.count);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let r = &self.records[mid * RECORD..mid * RECORD + RECORD];
            let s = u32::from_le_bytes([r[0], r[1], r[2], r[3]]);
            match s.cmp(&key) {
                core::cmp::Ordering::Less => lo = mid + 1,
                core::cmp::Ordering::Greater => hi = mid,
                core::cmp::Ordering::Equal => return Some((&r[4..], is_wide(c))),
            }
        }
        None
    }

    /// Advance width of `s` in pixels.
    pub fn width(&self, s: &str) -> i32 {
        s.chars().map(|c| if is_wide(c) { 16 } else { 8 }).sum()
    }
}
