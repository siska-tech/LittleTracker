//! Fixed-capacity text building without allocation.

pub struct Buf<const N: usize> {
    b: [u8; N],
    n: usize,
}

const HEX: &[u8; 16] = b"0123456789ABCDEF";

impl<const N: usize> Buf<N> {
    pub const fn new() -> Self {
        Self { b: [0; N], n: 0 }
    }
    pub fn len(&self) -> usize {
        self.n
    }
    pub fn is_empty(&self) -> bool {
        self.n == 0
    }
    pub fn clear(&mut self) -> &mut Self {
        self.n = 0;
        self
    }
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.b[..self.n]
    }
    pub fn push(&mut self, c: u8) -> &mut Self {
        if self.n < N {
            self.b[self.n] = c;
            self.n += 1;
        }
        self
    }
    pub fn str(&mut self, s: &str) -> &mut Self {
        for &c in s.as_bytes() {
            self.push(c);
        }
        self
    }
    pub fn bytes(&mut self, s: &[u8]) -> &mut Self {
        for &c in s {
            self.push(c);
        }
        self
    }
    pub fn hex1(&mut self, v: u8) -> &mut Self {
        self.push(HEX[(v & 15) as usize])
    }
    pub fn hex2(&mut self, v: u8) -> &mut Self {
        self.hex1(v >> 4).hex1(v)
    }
    pub fn num(&mut self, v: u32) -> &mut Self {
        let mut d = [0u8; 10];
        let mut n = 0;
        let mut v = v;
        loop {
            d[n] = b'0' + (v % 10) as u8;
            n += 1;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        for i in (0..n).rev() {
            self.push(d[i]);
        }
        self
    }
    pub fn signed(&mut self, v: i32) -> &mut Self {
        if v < 0 {
            self.push(b'-');
        } else {
            self.push(b'+');
        }
        self.num(v.unsigned_abs())
    }
    /// Right-align a number in `width` characters.
    pub fn num_w(&mut self, v: u32, width: usize) -> &mut Self {
        let mut t = Buf::<10>::new();
        t.num(v);
        for _ in t.len()..width {
            self.push(b' ');
        }
        self.bytes(t.as_bytes())
    }
}
