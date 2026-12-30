//! Bounds-checked little-endian reading, byte sinks and CRC-32.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatError {
    BadMagic,
    UnsupportedVersion,
    /// Data ended inside a structure.
    Truncated,
    /// A length, count or offset outside its structure or the file.
    Bounds,
    /// A field value outside its valid range (note, index, loop...).
    Value,
    /// An unknown critical chunk (upper-case first letter).
    UnknownChunk,
    BadCrc,
    /// Destination capacity exceeded (pattern pool, sample bank, buffer).
    Capacity,
    /// Unsupported feature in an imported file.
    Unsupported,
}

pub type Result<T> = core::result::Result<T, FormatError>;

pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub const fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    pub const fn pos(&self) -> usize {
        self.pos
    }
    pub const fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }
    pub fn is_empty(&self) -> bool {
        self.pos >= self.data.len()
    }
    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).ok_or(FormatError::Bounds)?;
        let s = self.data.get(self.pos..end).ok_or(FormatError::Truncated)?;
        self.pos = end;
        Ok(s)
    }
    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.bytes(1)?[0])
    }
    pub fn i8(&mut self) -> Result<i8> {
        Ok(self.u8()? as i8)
    }
    pub fn u16(&mut self) -> Result<u16> {
        let b = self.bytes(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    pub fn u16_be(&mut self) -> Result<u16> {
        let b = self.bytes(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }
    pub fn u32(&mut self) -> Result<u32> {
        let b = self.bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut a = [0; N];
        a.copy_from_slice(self.bytes(N)?);
        Ok(a)
    }
    pub fn skip(&mut self, n: usize) -> Result<()> {
        self.bytes(n).map(|_| ())
    }
}

/// Destination for encoders. Errors are latched by the sink.
pub trait Sink {
    fn put(&mut self, bytes: &[u8]);
    fn u8(&mut self, v: u8) {
        self.put(&[v]);
    }
    fn u16(&mut self, v: u16) {
        self.put(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.put(&v.to_le_bytes());
    }
}

/// Counts bytes only (size pass).
#[derive(Default)]
pub struct CountSink(pub usize);

impl Sink for CountSink {
    fn put(&mut self, bytes: &[u8]) {
        self.0 += bytes.len();
    }
}

/// Writes into a slice; `overflow` latches when it does not fit.
pub struct SliceSink<'a> {
    pub buf: &'a mut [u8],
    pub len: usize,
    pub overflow: bool,
}

impl<'a> SliceSink<'a> {
    pub fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, len: 0, overflow: false }
    }
}

impl Sink for SliceSink<'_> {
    fn put(&mut self, bytes: &[u8]) {
        match self.buf.get_mut(self.len..self.len + bytes.len()) {
            Some(d) => {
                d.copy_from_slice(bytes);
                self.len += bytes.len();
            }
            None => self.overflow = true,
        }
    }
}

/// Keeps only stream bytes `[start, start + window.len())`: lets a device
/// stream an encoder's output in fixed windows without a whole-file buffer.
pub struct WindowSink<'a> {
    pub window: &'a mut [u8],
    pub start: usize,
    /// Bytes of the stream seen so far (the total after a full pass).
    pub offset: usize,
    /// Window bytes filled.
    pub filled: usize,
}

impl<'a> WindowSink<'a> {
    pub fn new(window: &'a mut [u8], start: usize) -> Self {
        Self { window, start, offset: 0, filled: 0 }
    }
}

impl Sink for WindowSink<'_> {
    fn put(&mut self, bytes: &[u8]) {
        let (a, b) = (self.offset, self.offset + bytes.len());
        self.offset = b;
        let (wa, wb) = (self.start, self.start + self.window.len());
        let (lo, hi) = (a.max(wa), b.min(wb));
        if lo < hi {
            self.window[lo - wa..hi - wa].copy_from_slice(&bytes[lo - a..hi - a]);
            self.filled = self.filled.max(hi - wa);
        }
    }
}

/// CRC-32 (IEEE 802.3, reflected 0xEDB88320), table-free nibble version.
#[derive(Clone, Copy, Debug)]
pub struct Crc32(u32);

const NIBBLE: [u32; 16] = [
    0x0000_0000, 0x1DB7_1064, 0x3B6E_20C8, 0x26D9_30AC, 0x76DC_4190, 0x6B6B_51F4, 0x4DB2_6158, 0x5005_713C,
    0xEDB8_8320, 0xF00F_9344, 0xD6D6_A3E8, 0xCB61_B38C, 0x9B64_C2B0, 0x86D3_D2D4, 0xA00A_E278, 0xBDBD_F21C,
];

impl Crc32 {
    pub const fn new() -> Self {
        Self(0xffff_ffff)
    }
    pub fn update(&mut self, data: &[u8]) {
        let mut c = self.0;
        for &b in data {
            c ^= b as u32;
            c = (c >> 4) ^ NIBBLE[(c & 15) as usize];
            c = (c >> 4) ^ NIBBLE[(c & 15) as usize];
        }
        self.0 = c;
    }
    pub const fn value(&self) -> u32 {
        !self.0
    }
    pub fn of(data: &[u8]) -> u32 {
        let mut c = Self::new();
        c.update(data);
        c.value()
    }
}

impl Default for Crc32 {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_known_value() {
        assert_eq!(Crc32::of(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn window_sink_reassembles() {
        let data: [u8; 37] = core::array::from_fn(|i| i as u8);
        let mut out = [0u8; 37];
        for start in (0..37).step_by(8) {
            let mut w = [0u8; 8];
            let mut s = WindowSink::new(&mut w, start);
            for chunk in data.chunks(5) {
                s.put(chunk);
            }
            let n = s.filled;
            out[start..start + n].copy_from_slice(&w[..n]);
        }
        assert_eq!(out, data);
    }
}
