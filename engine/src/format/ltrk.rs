//! LTRK: the editable song file.
//!
//! ```text
//! "LTRK" u16 version=1 u16 flags=0
//! chunk*: id[4] u32 length payload
//!   INFO  channels rows speed bpm order_len loop_order volume reserved
//!   META  u8 n, title[n], u8 n, author[n]          (UTF-8)
//!   ORDR  order_len x channels pattern ids
//!   PATT  u8 id, packed rows                       (codec::write_pattern)
//!   INST  u8 index, instrument                     (codec::write_instrument)
//!   WAVE  u8 index, u16 length (32/64/128/256), i8 samples
//!   SMPL  u8 index, sample header (37 B), frames
//!   END   u32 CRC-32 of every byte before this chunk
//! ```
//! A chunk whose id starts with a lower-case letter is optional and is
//! skipped when unknown; an unknown upper-case chunk is an error. All
//! integers are little endian. INFO must come first and END last.
use super::bytes::{Crc32, CountSink, FormatError, Reader, Result, Sink, WindowSink};
use super::codec;
#[cfg(feature = "editor")]
use crate::song::Song;
use crate::song::{Info, MAX_CHANNELS, MAX_INSTRUMENTS, MAX_ORDERS, MAX_PATTERNS, MAX_SAMPLES, MAX_WAVES, NO_LOOP, NO_PATTERN, TEXT_LEN};

pub const MAGIC: [u8; 4] = *b"LTRK";
pub const VERSION: u16 = 1;

struct CrcSink<'a> {
    inner: &'a mut dyn Sink,
    crc: Crc32,
}

impl Sink for CrcSink<'_> {
    fn put(&mut self, bytes: &[u8]) {
        self.crc.update(bytes);
        self.inner.put(bytes);
    }
}

#[cfg(feature = "editor")]
fn chunk(sink: &mut dyn Sink, id: &[u8; 4], f: &dyn Fn(&mut dyn Sink)) {
    let mut count = CountSink::default();
    f(&mut count);
    sink.put(id);
    sink.u32(count.0 as u32);
    f(sink);
}

#[cfg(feature = "editor")]
fn body(song: &Song, sink: &mut dyn Sink) {
    sink.put(&MAGIC);
    sink.u16(VERSION);
    sink.u16(0);
    let info = song.info.sanitized();
    let ch = usize::from(info.channels);
    chunk(sink, b"INFO", &|s| {
        s.put(&[info.channels, info.rows, info.speed, info.bpm, info.order_len, info.loop_order, info.volume, 0]);
    });
    chunk(sink, b"META", &|s| {
        for text in [song.title(), song.author()] {
            s.u8(text.len() as u8);
            s.put(text.as_bytes());
        }
    });
    chunk(sink, b"ORDR", &|s| {
        for row in &song.orders[..usize::from(info.order_len)] {
            s.put(&row[..ch]);
        }
    });
    for id in 0..MAX_PATTERNS as u8 {
        if let Some(cells) = song.pattern_cells(id) {
            if cells.iter().all(|c| c.is_empty()) {
                continue;
            }
            chunk(sink, b"PATT", &|s| {
                s.u8(id);
                codec::write_pattern(cells, s);
            });
        }
    }
    for (index, inst) in song.instruments.iter().enumerate() {
        if *inst != crate::instrument::Instrument::EMPTY {
            chunk(sink, b"INST", &|s| {
                s.u8(index as u8);
                codec::write_instrument(inst, s);
            });
        }
    }
    for index in 0..MAX_WAVES {
        let len = song.wave_len[index] as usize;
        if len != 0 {
            chunk(sink, b"WAVE", &|s| {
                s.u8(index as u8);
                s.u16(len as u16);
                s.put(&song.waves[index][..len]);
            });
        }
    }
    for index in 0..MAX_SAMPLES {
        if let Some((info, data)) = crate::song::SongView::sample(song, index as u8) {
            chunk(sink, b"SMPL", &|s| {
                s.u8(index as u8);
                codec::write_sample_header(info, s);
                s.put(data);
            });
        }
    }
}

/// Encode `song` completely (host, tests).
#[cfg(feature = "editor")]
pub fn write(song: &Song, sink: &mut dyn Sink) {
    let mut crc_sink = CrcSink { inner: sink, crc: Crc32::new() };
    body(song, &mut crc_sink);
    let crc = crc_sink.crc.value();
    sink.put(b"END ");
    sink.u32(4);
    sink.u32(crc);
}

/// Total length and CRC (first pass of a windowed save).
#[cfg(feature = "editor")]
pub fn measure(song: &Song) -> (usize, u32) {
    let mut count = CountSink::default();
    let crc = {
        let mut crc_sink = CrcSink { inner: &mut count, crc: Crc32::new() };
        body(song, &mut crc_sink);
        crc_sink.crc.value()
    };
    (count.0 + 12, crc)
}

/// Fill `window` with stream bytes from `start`; returns bytes written.
/// `crc` comes from [`measure`] of the same, unchanged song.
#[cfg(feature = "editor")]
pub fn write_window(song: &Song, crc: u32, window: &mut [u8], start: usize) -> usize {
    let mut w = WindowSink::new(window, start);
    body(song, &mut w);
    w.put(b"END ");
    w.u32(4);
    w.u32(crc);
    w.filled
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Header,
    ChunkHeader,
    Payload,
    Skip,
    SampleData,
    Done,
}

const BUF: usize = 1536;

/// Streaming LTRK decoder: feed any slices in order. With a song it loads;
/// without one it only validates (so a bad file never replaces a song).
pub struct Decoder {
    state: State,
    buf: [u8; BUF],
    have: usize,
    id: [u8; 4],
    len: u32,
    left: u32,
    crc: Crc32,
    header_crc: Crc32,
    info: Option<Info>,
    seen_pattern: [u32; 8],
    seen_inst: u64,
    seen_wave: u16,
    seen_sample: u32,
    sample: u8,
    sample_at: usize,
    bank: usize,
    pub bytes: usize,
}

impl Decoder {
    pub const fn new() -> Self {
        Self {
            state: State::Header,
            buf: [0; BUF],
            have: 0,
            id: [0; 4],
            len: 0,
            left: 0,
            crc: Crc32::new(),
            header_crc: Crc32::new(),
            info: None,
            seen_pattern: [0; 8],
            seen_inst: 0,
            seen_wave: 0,
            seen_sample: 0,
            sample: 0,
            sample_at: 0,
            bank: 0,
            bytes: 0,
        }
    }

    pub fn info(&self) -> Option<Info> {
        self.info
    }

    pub fn is_done(&self) -> bool {
        self.state == State::Done
    }

    /// Call after the last byte.
    pub fn finish(&self) -> Result<()> {
        match self.state {
            State::Done => Ok(()),
            _ => Err(FormatError::Truncated),
        }
    }

    #[cfg(feature = "editor")]
    pub fn feed(&mut self, mut song: Option<&mut Song>, mut data: &[u8]) -> Result<()> {
        if self.bytes == 0 && self.state == State::Header {
            if let Some(s) = song.as_deref_mut() {
                s.clear();
            }
        }
        while !data.is_empty() {
            match self.state {
                State::Done => return Err(FormatError::Bounds),
                State::Header | State::ChunkHeader => {
                    if self.have == 0 {
                        // END's CRC covers the bytes before its header.
                        self.header_crc = self.crc;
                    }
                    let need = 8;
                    let n = (need - self.have).min(data.len());
                    self.buf[self.have..self.have + n].copy_from_slice(&data[..n]);
                    self.take(&data[..n]);
                    data = &data[n..];
                    self.have += n;
                    if self.have < need {
                        continue;
                    }
                    self.have = 0;
                    if self.state == State::Header {
                        if self.buf[..4] != MAGIC {
                            return Err(FormatError::BadMagic);
                        }
                        if u16::from_le_bytes([self.buf[4], self.buf[5]]) != VERSION {
                            return Err(FormatError::UnsupportedVersion);
                        }
                        self.state = State::ChunkHeader;
                        continue;
                    }
                    self.id.copy_from_slice(&self.buf[..4]);
                    self.len = u32::from_le_bytes([self.buf[4], self.buf[5], self.buf[6], self.buf[7]]);
                    self.left = self.len;
                    self.begin_chunk(song.as_deref_mut())?;
                }
                State::Payload => {
                    let n = (self.left as usize).min(data.len());
                    let end = self.have + n;
                    if end > BUF {
                        return Err(FormatError::Bounds);
                    }
                    self.buf[self.have..end].copy_from_slice(&data[..n]);
                    self.take(&data[..n]);
                    data = &data[n..];
                    self.have = end;
                    self.left -= n as u32;
                    if self.left == 0 {
                        let len = self.have;
                        self.have = 0;
                        self.end_chunk(song.as_deref_mut(), len)?;
                    }
                }
                State::Skip => {
                    let n = (self.left as usize).min(data.len());
                    self.take(&data[..n]);
                    data = &data[n..];
                    self.left -= n as u32;
                    if self.left == 0 {
                        self.state = State::ChunkHeader;
                    }
                }
                State::SampleData => {
                    let n = (self.left as usize).min(data.len());
                    if let Some(s) = song.as_deref_mut() {
                        s.bank[self.sample_at..self.sample_at + n].copy_from_slice(&data[..n]);
                    }
                    self.sample_at += n;
                    self.take(&data[..n]);
                    data = &data[n..];
                    self.left -= n as u32;
                    if self.left == 0 {
                        if let Some(s) = song.as_deref_mut() {
                            s.bank_used = self.sample_at as u32;
                        }
                        self.bank = self.sample_at;
                        self.state = State::ChunkHeader;
                    }
                }
            }
        }
        Ok(())
    }

    fn take(&mut self, bytes: &[u8]) {
        self.crc.update(bytes);
        self.bytes += bytes.len();
    }

    #[cfg(feature = "editor")]
    fn begin_chunk(&mut self, song: Option<&mut Song>) -> Result<()> {
        let critical = self.id[0].is_ascii_uppercase();
        let known = matches!(&self.id, b"INFO" | b"META" | b"ORDR" | b"PATT" | b"INST" | b"WAVE" | b"SMPL" | b"END ");
        if self.info.is_none() && self.id != *b"INFO" && critical {
            return Err(FormatError::Value);
        }
        if !known {
            if critical {
                return Err(FormatError::UnknownChunk);
            }
            self.state = if self.left == 0 { State::ChunkHeader } else { State::Skip };
            return Ok(());
        }
        if self.id == *b"END " {
            if self.len != 4 {
                return Err(FormatError::Bounds);
            }
            // The CRC covers the bytes before this chunk header.
            self.state = State::Payload;
            return Ok(());
        }
        if self.id == *b"SMPL" {
            if (self.len as usize) < 1 + codec::SAMPLE_HEADER {
                return Err(FormatError::Bounds);
            }
            // Buffer the header; the frames stream into the bank.
            self.state = State::Payload;
            self.left = (1 + codec::SAMPLE_HEADER) as u32;
            let _ = song;
            return Ok(());
        }
        if self.len as usize > BUF {
            return Err(FormatError::Bounds);
        }
        if self.left == 0 {
            return Err(FormatError::Bounds);
        }
        self.state = State::Payload;
        Ok(())
    }

    #[cfg(feature = "editor")]
    fn end_chunk(&mut self, mut song: Option<&mut Song>, len: usize) -> Result<()> {
        let data = &self.buf[..len];
        let mut r = Reader::new(data);
        self.state = State::ChunkHeader;
        match &self.id {
            b"INFO" => {
                if self.info.is_some() || len < 7 {
                    return Err(FormatError::Value);
                }
                let b = r.array::<7>()?;
                let info = Info { channels: b[0], rows: b[1], speed: b[2], bpm: b[3], order_len: b[4], loop_order: b[5], volume: b[6] };
                if !(1..=MAX_CHANNELS as u8).contains(&info.channels)
                    || !(1..=128).contains(&info.rows)
                    || !(1..=31).contains(&info.speed)
                    || info.bpm < 32
                    || !(1..=MAX_ORDERS as u8).contains(&info.order_len)
                    || (info.loop_order != NO_LOOP && info.loop_order >= info.order_len)
                    || info.volume > 64
                {
                    return Err(FormatError::Value);
                }
                self.info = Some(info);
                if let Some(s) = song.as_deref_mut() {
                    s.info = info;
                }
            }
            b"META" => {
                let mut texts = [[0u8; TEXT_LEN]; 2];
                for t in &mut texts {
                    let n = r.u8()? as usize;
                    let bytes = r.bytes(n)?;
                    let s = core::str::from_utf8(bytes).map_err(|_| FormatError::Value)?;
                    Song::set_text(t, s);
                }
                if let Some(s) = song.as_deref_mut() {
                    (s.title, s.author) = (texts[0], texts[1]);
                }
            }
            b"ORDR" => {
                let info = self.info.ok_or(FormatError::Value)?;
                let ch = usize::from(info.channels);
                if len != ch * usize::from(info.order_len) {
                    return Err(FormatError::Bounds);
                }
                for (o, row) in data.chunks(ch).enumerate() {
                    for (c, &p) in row.iter().enumerate() {
                        if p != NO_PATTERN && p as usize >= MAX_PATTERNS {
                            return Err(FormatError::Value);
                        }
                        if let Some(s) = song.as_deref_mut() {
                            s.orders[o][c] = p;
                        }
                    }
                }
            }
            b"PATT" => {
                let info = self.info.ok_or(FormatError::Value)?;
                let id = r.u8()?;
                if id as usize >= MAX_PATTERNS || self.seen_pattern[id as usize / 32] & (1 << (id % 32)) != 0 {
                    return Err(FormatError::Value);
                }
                self.seen_pattern[id as usize / 32] |= 1 << (id % 32);
                let rows = usize::from(info.rows);
                match song.as_deref_mut() {
                    Some(s) => {
                        let cells = s.pattern_mut(id).map_err(|_| FormatError::Capacity)?;
                        codec::read_pattern(&mut r, rows, |row, c| cells[row] = c)?;
                    }
                    None => codec::scan_pattern(&mut r, rows)?,
                }
                if !r.is_empty() {
                    return Err(FormatError::Bounds);
                }
            }
            b"INST" => {
                let index = r.u8()? as usize;
                if index >= MAX_INSTRUMENTS || self.seen_inst & (1 << index) != 0 {
                    return Err(FormatError::Value);
                }
                self.seen_inst |= 1 << index;
                let inst = codec::read_instrument(&mut r)?;
                if !r.is_empty() {
                    return Err(FormatError::Bounds);
                }
                if let Some(s) = song.as_deref_mut() {
                    s.instruments[index] = inst;
                }
            }
            b"WAVE" => {
                let index = r.u8()? as usize;
                let n = r.u16()? as usize;
                if index >= MAX_WAVES || !matches!(n, 32 | 64 | 128 | 256) || self.seen_wave & (1 << index) != 0 {
                    return Err(FormatError::Value);
                }
                self.seen_wave |= 1 << index;
                let w = r.bytes(n)?;
                if !r.is_empty() {
                    return Err(FormatError::Bounds);
                }
                if let Some(s) = song.as_deref_mut() {
                    s.waves[index][..n].copy_from_slice(w);
                    s.wave_len[index] = n as u16;
                }
            }
            b"SMPL" => {
                let index = r.u8()? as usize;
                if index >= MAX_SAMPLES || self.seen_sample & (1 << index) != 0 {
                    return Err(FormatError::Value);
                }
                self.seen_sample |= 1 << index;
                let mut header = codec::read_sample_header(&mut r)?;
                let bytes = header.bytes() as usize;
                if self.len as usize != 1 + codec::SAMPLE_HEADER + bytes {
                    return Err(FormatError::Bounds);
                }
                let start = (self.bank + 1) & !1;
                if start + bytes > crate::song::SAMPLE_BANK {
                    return Err(FormatError::Capacity);
                }
                header.offset = start as u32;
                if let Some(s) = song.as_deref_mut() {
                    s.samples[index] = header;
                }
                self.sample = index as u8;
                self.sample_at = start;
                self.left = bytes as u32;
                self.state = State::SampleData;
            }
            b"END " => {
                let want = r.u32()?;
                if want != self.header_crc.value() {
                    return Err(FormatError::BadCrc);
                }
                self.state = State::Done;
            }
            _ => return Err(FormatError::UnknownChunk),
        }
        Ok(())
    }
}

impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}
