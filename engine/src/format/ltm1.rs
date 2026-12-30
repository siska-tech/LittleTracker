//! LTM1: compact music + sound-effect bank for games, played in place.
//!
//! ```text
//! 0   "LTM1" u16 version=1 u16 flags=0
//! 8   u32 total length, u32 CRC-32 of bytes 16..total
//! 16  u8 songs, sfx, instruments, waves, samples, 3 x reserved
//! 24  u32 offsets of the instrument, wave, sample, song and sfx tables
//! 44  tables: count x u32 absolute item offsets, in that order
//!     instrument items  (codec::write_instrument)
//!     wave items        u16 length, i8 samples
//!     sample items      header (37 B), u8 pad to even, frames
//!     song items        channels rows speed bpm order_len loop_order volume
//!                       patterns, u8 n + title, orders (order_len x channels,
//!                       dense pattern index or 0xff), patterns x u32 offsets,
//!                       packed patterns
//!     sfx items         rows speed bpm priority volume, 3 x reserved, packed pattern
//! ```
//! Instruments, waves and samples are shared by every song and sound
//! effect in the bank; identical ones are stored once. Patterns are stored
//! once per song (identical patterns merged) and unreferenced ones are
//! dropped. Everything is validated by [`Ltm1::open`]; playback then reads
//! the borrowed bytes without copying them.
use super::bytes::{Crc32, FormatError, Reader, Result};
use super::codec;
use crate::instrument::{Instrument, SampleInfo};
use crate::song::{Cell, Info, MAX_CHANNELS, MAX_ORDERS, NO_LOOP, NO_PATTERN, SongView};

pub const MAGIC: [u8; 4] = *b"LTM1";
pub const VERSION: u16 = 1;
pub const HEADER: usize = 44;
pub const MAX_SONGS: usize = 16;
pub const MAX_SFX: usize = 64;
pub const MAX_BANK_INSTRUMENTS: usize = 255;
pub const MAX_BANK_WAVES: usize = 16;
pub const MAX_BANK_SAMPLES: usize = 32;
const SONG_FIXED: usize = 8;
const SFX_FIXED: usize = 8;

fn u32_at(d: &[u8], at: usize) -> Result<u32> {
    let b = d.get(at..at + 4).ok_or(FormatError::Bounds)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// A validated LTM1 file.
#[derive(Clone, Copy, Debug)]
pub struct Ltm1<'a> {
    data: &'a [u8],
    counts: [u8; 5],
    tables: [u32; 5],
}

const INST: usize = 0;
const WAVE: usize = 1;
const SAMPLE: usize = 2;
const SONG: usize = 3;
const SFX: usize = 4;

/// Sound-effect description.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SfxInfo {
    pub rows: u8,
    pub speed: u8,
    pub bpm: u8,
    pub priority: u8,
    pub volume: u8,
    pattern: u32,
}

impl<'a> Ltm1<'a> {
    /// Check the header, CRC, every table, item and pattern.
    pub fn open(data: &'a [u8]) -> Result<Self> {
        if data.len() < HEADER || data[..4] != MAGIC {
            return Err(FormatError::BadMagic);
        }
        if u16::from_le_bytes([data[4], data[5]]) != VERSION {
            return Err(FormatError::UnsupportedVersion);
        }
        let total = u32_at(data, 8)? as usize;
        if total != data.len() {
            return Err(FormatError::Bounds);
        }
        if Crc32::of(&data[16..]) != u32_at(data, 12)? {
            return Err(FormatError::BadCrc);
        }
        let counts = [data[18], data[19], data[20], data[16], data[17]];
        if counts[SONG] as usize > MAX_SONGS || counts[SFX] as usize > MAX_SFX {
            return Err(FormatError::Bounds);
        }
        let mut tables = [0u32; 5];
        for (i, t) in tables.iter_mut().enumerate() {
            *t = u32_at(data, 24 + 4 * i)?;
            let end = (*t as usize).checked_add(counts[i] as usize * 4).ok_or(FormatError::Bounds)?;
            if (*t as usize) < HEADER || end > total {
                return Err(FormatError::Bounds);
            }
        }
        let file = Self { data, counts, tables };
        for i in 0..counts[INST] {
            file.instrument(i)?;
        }
        for i in 0..counts[WAVE] {
            file.wave(i)?;
        }
        for i in 0..counts[SAMPLE] {
            file.sample(i)?;
        }
        for i in 0..counts[SONG] {
            let s = file.song_item(i)?;
            for p in 0..s.patterns {
                let off = file.pattern_offset(&s, p)?;
                let mut r = Reader::new(data.get(off..).ok_or(FormatError::Bounds)?);
                codec::scan_pattern(&mut r, s.info.rows as usize)?;
            }
            // Instrument references must exist.
            for p in 0..s.patterns {
                let off = file.pattern_offset(&s, p)?;
                let mut r = Reader::new(&data[off..]);
                let mut bad = false;
                codec::read_pattern(&mut r, s.info.rows as usize, |_, c| bad |= c.inst > counts[INST])?;
                if bad {
                    return Err(FormatError::Value);
                }
            }
        }
        for i in 0..counts[SFX] {
            let s = file.sfx(i)?;
            let mut r = Reader::new(data.get(s.pattern as usize..).ok_or(FormatError::Bounds)?);
            let mut bad = false;
            codec::read_pattern(&mut r, s.rows as usize, |_, c| bad |= c.inst > counts[INST])?;
            if bad {
                return Err(FormatError::Value);
            }
        }
        Ok(file)
    }

    pub fn bytes(&self) -> &'a [u8] {
        self.data
    }
    pub fn songs(&self) -> u8 {
        self.counts[SONG]
    }
    pub fn sfx_count(&self) -> u8 {
        self.counts[SFX]
    }
    pub fn instruments(&self) -> u8 {
        self.counts[INST]
    }

    fn item(&self, table: usize, index: u8) -> Result<usize> {
        if index >= self.counts[table] {
            return Err(FormatError::Bounds);
        }
        let off = u32_at(self.data, self.tables[table] as usize + 4 * index as usize)? as usize;
        if off < HEADER || off >= self.data.len() {
            return Err(FormatError::Bounds);
        }
        Ok(off)
    }

    pub fn instrument(&self, index: u8) -> Result<Instrument> {
        let off = self.item(INST, index)?;
        codec::read_instrument(&mut Reader::new(&self.data[off..]))
    }

    pub fn wave(&self, index: u8) -> Result<&'a [u8]> {
        let off = self.item(WAVE, index)?;
        let mut r = Reader::new(&self.data[off..]);
        let n = r.u16()? as usize;
        if !matches!(n, 32 | 64 | 128 | 256) {
            return Err(FormatError::Value);
        }
        r.bytes(n)
    }

    pub fn sample(&self, index: u8) -> Result<(SampleInfo, &'a [u8])> {
        let off = self.item(SAMPLE, index)?;
        let mut r = Reader::new(&self.data[off..]);
        let mut info = codec::read_sample_header(&mut r)?;
        let start = (off + codec::SAMPLE_HEADER + 1) & !1;
        let bytes = info.bytes() as usize;
        let data = self.data.get(start..start + bytes).ok_or(FormatError::Bounds)?;
        info.offset = start as u32;
        Ok((info, data))
    }

    fn song_item(&self, index: u8) -> Result<SongItem<'a>> {
        let off = self.item(SONG, index)?;
        let mut r = Reader::new(&self.data[off..]);
        let b = r.array::<SONG_FIXED>()?;
        let info = Info { channels: b[0], rows: b[1], speed: b[2], bpm: b[3], order_len: b[4], loop_order: b[5], volume: b[6] };
        let patterns = b[7];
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
        let title_len = r.u8()? as usize;
        let title = r.bytes(title_len)?;
        let orders_at = off + r.pos();
        let orders = r.bytes(info.order_len as usize * info.channels as usize)?;
        if orders.iter().any(|&p| p != NO_PATTERN && p >= patterns) {
            return Err(FormatError::Value);
        }
        let table = off + r.pos();
        r.skip(patterns as usize * 4)?;
        Ok(SongItem { info, patterns, title, orders: orders_at as u32, table: table as u32 })
    }

    fn pattern_offset(&self, s: &SongItem<'_>, index: u8) -> Result<usize> {
        let off = u32_at(self.data, s.table as usize + 4 * index as usize)? as usize;
        if off < HEADER || off >= self.data.len() {
            return Err(FormatError::Bounds);
        }
        Ok(off)
    }

    pub fn sfx(&self, index: u8) -> Result<SfxInfo> {
        let off = self.item(SFX, index)?;
        let b = self.data.get(off..off + SFX_FIXED).ok_or(FormatError::Bounds)?;
        if !(1..=128).contains(&b[0]) || !(1..=31).contains(&b[1]) || b[2] < 32 || b[4] > 64 {
            return Err(FormatError::Value);
        }
        Ok(SfxInfo { rows: b[0], speed: b[1], bpm: b[2], priority: b[3], volume: b[4], pattern: (off + SFX_FIXED) as u32 })
    }

    /// Title of song `index` (may be empty).
    pub fn title(&self, index: u8) -> &'a str {
        self.song_item(index).ok().and_then(|s| core::str::from_utf8(s.title).ok()).unwrap_or("")
    }

    fn cell_at(&self, pattern_off: usize, rows: u8, row: u8) -> Cell {
        let mut found = Cell::EMPTY;
        let Some(d) = self.data.get(pattern_off..) else { return found };
        let mut r = Reader::new(d);
        // Validated at open; stop as soon as the row is passed.
        let mut next = 0usize;
        while let Ok(skip) = r.u8() {
            if skip == codec::END_OF_PATTERN {
                break;
            }
            let at = next + skip as usize;
            if at > row as usize || at >= rows as usize {
                break;
            }
            let Ok(flags) = r.u8() else { break };
            let mut c = Cell::EMPTY;
            let field = |bit: u8, r: &mut Reader<'_>| if flags & bit != 0 { r.u8().unwrap_or(0) } else { 0 };
            c.note = field(1, &mut r);
            c.inst = field(2, &mut r);
            c.vol = field(4, &mut r);
            for i in 0..2 {
                if flags & (8 << i) != 0 {
                    c.fx[i].cmd = r.u8().unwrap_or(0);
                    c.fx[i].param = r.u8().unwrap_or(0);
                }
            }
            if at == row as usize {
                found = c;
                break;
            }
            next = at + 1;
        }
        found
    }
}

#[derive(Clone, Copy, Debug)]
struct SongItem<'a> {
    info: Info,
    patterns: u8,
    title: &'a [u8],
    orders: u32,
    table: u32,
}

/// An LTM1 file with its instruments decoded into caller-sized storage
/// (`N` >= the file's instrument count).
pub struct Bank<'a, const N: usize> {
    pub file: Ltm1<'a>,
    insts: [Instrument; N],
    waves: [&'a [u8]; MAX_BANK_WAVES],
    samples: [(SampleInfo, &'a [u8]); MAX_BANK_SAMPLES],
}

impl<'a, const N: usize> Bank<'a, N> {
    pub fn new(file: Ltm1<'a>) -> Result<Self> {
        if file.instruments() as usize > N {
            return Err(FormatError::Capacity);
        }
        let mut insts = [Instrument::EMPTY; N];
        for (i, slot) in insts.iter_mut().enumerate().take(file.instruments() as usize) {
            *slot = file.instrument(i as u8)?;
        }
        if file.counts[WAVE] as usize > MAX_BANK_WAVES || file.counts[SAMPLE] as usize > MAX_BANK_SAMPLES {
            return Err(FormatError::Capacity);
        }
        let mut waves: [&'a [u8]; MAX_BANK_WAVES] = [&[]; MAX_BANK_WAVES];
        for (i, w) in waves.iter_mut().enumerate().take(file.counts[WAVE] as usize) {
            *w = file.wave(i as u8)?;
        }
        let mut samples: [(SampleInfo, &'a [u8]); MAX_BANK_SAMPLES] = [(SampleInfo::EMPTY, &[]); MAX_BANK_SAMPLES];
        for (i, slot) in samples.iter_mut().enumerate().take(file.counts[SAMPLE] as usize) {
            *slot = file.sample(i as u8)?;
        }
        Ok(Self { file, insts, waves, samples })
    }

    pub fn song(&self, index: u8) -> Option<SongRef<'_, 'a, N>> {
        let item = self.file.song_item(index).ok()?;
        Some(SongRef { bank: self, item })
    }

    pub fn sfx(&self, index: u8) -> Option<SfxRef<'_, 'a, N>> {
        let info = self.file.sfx(index).ok()?;
        Some(SfxRef { bank: self, info })
    }

    fn instrument(&self, index: u8) -> Option<&Instrument> {
        self.insts.get(index as usize).filter(|_| index < self.file.instruments())
    }

    fn wave(&self, index: u8) -> &[u8] {
        self.waves.get(index as usize).copied().unwrap_or(&[])
    }

    fn sample(&self, index: u8) -> Option<(&SampleInfo, &[u8])> {
        let (info, data) = self.samples.get(index as usize)?;
        (info.frames != 0).then_some((info, *data))
    }
}

/// One song of a bank, as a [`SongView`].
#[derive(Clone, Copy)]
pub struct SongRef<'b, 'a, const N: usize> {
    bank: &'b Bank<'a, N>,
    item: SongItem<'a>,
}

impl<const N: usize> SongRef<'_, '_, N> {
    pub fn title(&self) -> &str {
        core::str::from_utf8(self.item.title).unwrap_or("")
    }
}

impl<const N: usize> SongView for SongRef<'_, '_, N> {
    fn info(&self) -> Info {
        self.item.info
    }
    fn order(&self, pos: u8, channel: u8) -> u8 {
        let i = self.item.info;
        if pos >= i.order_len || channel >= i.channels {
            return NO_PATTERN;
        }
        let at = self.item.orders as usize + pos as usize * i.channels as usize + channel as usize;
        self.bank.file.data.get(at).copied().unwrap_or(NO_PATTERN)
    }
    fn cell(&self, pattern: u8, row: u8) -> Cell {
        if pattern >= self.item.patterns {
            return Cell::EMPTY;
        }
        match self.bank.file.pattern_offset(&self.item, pattern) {
            Ok(off) => self.bank.file.cell_at(off, self.item.info.rows, row),
            Err(_) => Cell::EMPTY,
        }
    }
    fn instrument(&self, index: u8) -> Option<&Instrument> {
        self.bank.instrument(index)
    }
    fn wave(&self, index: u8) -> &[u8] {
        self.bank.wave(index)
    }
    fn sample(&self, index: u8) -> Option<(&SampleInfo, &[u8])> {
        self.bank.sample(index)
    }
}

/// One sound effect of a bank, as a one-channel, one-pattern song.
#[derive(Clone, Copy)]
pub struct SfxRef<'b, 'a, const N: usize> {
    bank: &'b Bank<'a, N>,
    pub info: SfxInfo,
}

impl<const N: usize> SongView for SfxRef<'_, '_, N> {
    fn info(&self) -> Info {
        Info {
            channels: 1,
            rows: self.info.rows,
            speed: self.info.speed,
            bpm: self.info.bpm,
            order_len: 1,
            loop_order: NO_LOOP,
            volume: self.info.volume,
        }
    }
    fn order(&self, pos: u8, channel: u8) -> u8 {
        if pos == 0 && channel == 0 { 0 } else { NO_PATTERN }
    }
    fn cell(&self, pattern: u8, row: u8) -> Cell {
        if pattern != 0 {
            return Cell::EMPTY;
        }
        self.bank.file.cell_at(self.info.pattern as usize, self.info.rows, row)
    }
    fn instrument(&self, index: u8) -> Option<&Instrument> {
        self.bank.instrument(index)
    }
    fn wave(&self, index: u8) -> &[u8] {
        self.bank.wave(index)
    }
    fn sample(&self, index: u8) -> Option<(&SampleInfo, &[u8])> {
        self.bank.sample(index)
    }
}

#[cfg(feature = "editor")]
pub use writer::*;

#[cfg(feature = "editor")]
mod writer {
    use super::*;
    use crate::format::bytes::{CountSink, Sink, WindowSink};
    use crate::song::{MAX_INSTRUMENTS, MAX_PATTERNS, MAX_ROWS, MAX_SAMPLES, MAX_WAVES, Song};

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Stats {
        pub bytes: usize,
        pub instruments: usize,
        pub waves: usize,
        pub samples: usize,
        pub patterns: usize,
        /// Wxx effects that may refer to a remapped wave number.
        pub wave_warnings: usize,
    }

    #[derive(Clone, Copy)]
    struct Sfx {
        song: u8,
        pattern: u8,
        priority: u8,
    }

    /// Builds an LTM1 bank from editable songs.
    pub struct Builder<'s> {
        songs: [Option<&'s Song>; MAX_SONGS],
        music: [bool; MAX_SONGS],
        song_count: usize,
        sfx: [Sfx; MAX_SFX],
        sfx_count: usize,
        inst_map: [[u8; MAX_INSTRUMENTS]; MAX_SONGS],
        wave_map: [[u8; MAX_WAVES]; MAX_SONGS],
        sample_map: [[u8; MAX_SAMPLES]; MAX_SONGS],
        insts: [(u8, u8); MAX_BANK_INSTRUMENTS],
        inst_count: usize,
        waves: [(u8, u8); MAX_BANK_WAVES],
        wave_count: usize,
        samples: [(u8, u8); MAX_BANK_SAMPLES],
        sample_count: usize,
        prepared: bool,
    }

    const UNUSED: u8 = 0xff;

    impl<'s> Builder<'s> {
        pub fn new() -> Self {
            Self {
                songs: [None; MAX_SONGS],
                music: [false; MAX_SONGS],
                song_count: 0,
                sfx: [Sfx { song: 0, pattern: 0, priority: 0 }; MAX_SFX],
                sfx_count: 0,
                inst_map: [[UNUSED; MAX_INSTRUMENTS]; MAX_SONGS],
                wave_map: [[UNUSED; MAX_WAVES]; MAX_SONGS],
                sample_map: [[UNUSED; MAX_SAMPLES]; MAX_SONGS],
                insts: [(0, 0); MAX_BANK_INSTRUMENTS],
                inst_count: 0,
                waves: [(0, 0); MAX_BANK_WAVES],
                wave_count: 0,
                samples: [(0, 0); MAX_BANK_SAMPLES],
                sample_count: 0,
                prepared: false,
            }
        }

        /// Add a song played as music.
        pub fn add_song(&mut self, song: &'s Song) -> Result<u8> {
            self.add(song, true)
        }

        /// Add a song used only as a source of sound-effect patterns.
        pub fn add_sfx_source(&mut self, song: &'s Song) -> Result<u8> {
            self.add(song, false)
        }

        fn add(&mut self, song: &'s Song, music: bool) -> Result<u8> {
            if self.song_count == MAX_SONGS {
                return Err(FormatError::Capacity);
            }
            self.songs[self.song_count] = Some(song);
            self.music[self.song_count] = music;
            self.song_count += 1;
            self.prepared = false;
            Ok((self.song_count - 1) as u8)
        }

        /// Sound effect = pattern `pattern` of song `song`, played on one voice.
        pub fn add_sfx(&mut self, song: u8, pattern: u8, priority: u8) -> Result<u8> {
            if self.sfx_count == MAX_SFX || song as usize >= self.song_count {
                return Err(FormatError::Capacity);
            }
            self.sfx[self.sfx_count] = Sfx { song, pattern, priority };
            self.sfx_count += 1;
            self.prepared = false;
            Ok((self.sfx_count - 1) as u8)
        }

        fn song(&self, i: usize) -> &'s Song {
            self.songs[i].expect("added song")
        }

        /// Songs that are only an SFX source contribute no song item.
        fn is_music(&self, i: usize) -> bool {
            self.music[i]
        }

        /// Dense pattern list of song `i`: (map id -> dense, representative ids, count).
        fn patterns(&self, i: usize) -> ([u8; MAX_PATTERNS], [u8; MAX_PATTERNS], usize) {
            let s = self.song(i);
            let mut map = [NO_PATTERN; MAX_PATTERNS];
            let mut reps = [0u8; MAX_PATTERNS];
            let mut n = 0;
            let ch = s.info.channels as usize;
            for row in &s.orders[..s.info.order_len as usize] {
                for &id in &row[..ch] {
                    if id == NO_PATTERN || map[id as usize] != NO_PATTERN {
                        continue;
                    }
                    let cells = s.pattern_cells(id);
                    let empty = cells.is_none_or(|c| c.iter().all(Cell::is_empty));
                    let found = reps[..n].iter().position(|&r| {
                        let rc = s.pattern_cells(r);
                        match (rc, cells) {
                            (Some(a), Some(b)) => a == b,
                            (None, _) | (_, None) => {
                                rc.is_none_or(|c| c.iter().all(Cell::is_empty)) && empty
                            }
                        }
                    });
                    map[id as usize] = match found {
                        Some(f) => f as u8,
                        None => {
                            reps[n] = id;
                            n += 1;
                            (n - 1) as u8
                        }
                    };
                }
            }
            (map, reps, n)
        }

        fn mark_used(&self, cells: &[Cell], used: &mut [bool; MAX_INSTRUMENTS]) {
            for c in cells {
                if c.inst != 0 && (c.inst as usize) <= MAX_INSTRUMENTS {
                    used[c.inst as usize - 1] = true;
                }
            }
        }

        fn remapped(&self, song: usize, inst: &Instrument) -> Instrument {
            let mut i = *inst;
            match i.kind {
                crate::instrument::Kind::Wavetable => {
                    i.wave = *self.wave_map[song].get(i.wave as usize).unwrap_or(&0);
                    let m = &mut i.macros[crate::instrument::MacroKind::Wave as usize];
                    for v in &mut m.values[..m.len as usize] {
                        *v = *self.wave_map[song].get(*v as usize).unwrap_or(&0);
                    }
                }
                crate::instrument::Kind::Sample => {
                    i.sample = *self.sample_map[song].get(i.sample as usize).unwrap_or(&0);
                }
                _ => {}
            }
            i
        }

        /// Deduplicate instruments, waves and samples across all songs.
        pub fn prepare(&mut self) -> Result<()> {
            self.inst_count = 0;
            self.wave_count = 0;
            self.sample_count = 0;
            for si in 0..self.song_count {
                let s = self.song(si);
                for w in 0..MAX_WAVES {
                    self.wave_map[si][w] = UNUSED;
                    let data = s.wave(w as u8);
                    if data.is_empty() {
                        continue;
                    }
                    let found = self.waves[..self.wave_count]
                        .iter()
                        .position(|&(a, b)| self.song(a as usize).wave(b) == data);
                    self.wave_map[si][w] = match found {
                        Some(f) => f as u8,
                        None => {
                            if self.wave_count == MAX_BANK_WAVES {
                                return Err(FormatError::Capacity);
                            }
                            self.waves[self.wave_count] = (si as u8, w as u8);
                            self.wave_count += 1;
                            (self.wave_count - 1) as u8
                        }
                    };
                }
                for k in 0..MAX_SAMPLES {
                    self.sample_map[si][k] = UNUSED;
                    let Some((info, data)) = s.sample(k as u8) else { continue };
                    let found = self.samples[..self.sample_count].iter().position(|&(a, b)| {
                        self.song(a as usize).sample(b).is_some_and(|(i2, d2)| {
                            let mut x = *i2;
                            x.offset = info.offset;
                            x == *info && d2 == data
                        })
                    });
                    self.sample_map[si][k] = match found {
                        Some(f) => f as u8,
                        None => {
                            if self.sample_count == MAX_BANK_SAMPLES {
                                return Err(FormatError::Capacity);
                            }
                            self.samples[self.sample_count] = (si as u8, k as u8);
                            self.sample_count += 1;
                            (self.sample_count - 1) as u8
                        }
                    };
                }
                let mut used = [false; MAX_INSTRUMENTS];
                if self.is_music(si) {
                    let (_, reps, n) = self.patterns(si);
                    for &id in &reps[..n] {
                        if let Some(c) = s.pattern_cells(id) {
                            self.mark_used(c, &mut used);
                        }
                    }
                }
                for fx in &self.sfx[..self.sfx_count] {
                    if fx.song as usize == si {
                        if let Some(c) = s.pattern_cells(fx.pattern) {
                            self.mark_used(c, &mut used);
                        }
                    }
                }
                for k in 0..MAX_INSTRUMENTS {
                    self.inst_map[si][k] = UNUSED;
                    if !used[k] {
                        continue;
                    }
                    let mine = self.remapped(si, &s.instruments[k]);
                    let found = self.insts[..self.inst_count]
                        .iter()
                        .position(|&(a, b)| self.remapped(a as usize, &self.song(a as usize).instruments[b as usize]) == mine);
                    self.inst_map[si][k] = match found {
                        Some(f) => f as u8,
                        None => {
                            if self.inst_count == MAX_BANK_INSTRUMENTS {
                                return Err(FormatError::Capacity);
                            }
                            self.insts[self.inst_count] = (si as u8, k as u8);
                            self.inst_count += 1;
                            (self.inst_count - 1) as u8
                        }
                    };
                }
            }
            self.prepared = true;
            Ok(())
        }

        fn write_cells(&self, song: usize, cells: &[Cell], rows: usize, sink: &mut dyn Sink) {
            let mut buf = [Cell::EMPTY; MAX_ROWS];
            for (d, c) in buf.iter_mut().zip(cells.iter()).take(rows) {
                *d = *c;
                if d.inst != 0 {
                    let m = self.inst_map[song][(d.inst - 1) as usize];
                    d.inst = if m == UNUSED { 0 } else { m + 1 };
                }
            }
            codec::write_pattern(&buf[..rows], sink);
        }

        fn music_songs(&self) -> impl Iterator<Item = usize> + '_ {
            (0..self.song_count).filter(|&i| self.is_music(i))
        }

        fn song_body(&self, si: usize, start: usize, sink: &mut dyn Sink) {
            let s = self.song(si);
            let info = s.info.sanitized();
            let (map, reps, n) = self.patterns(si);
            sink.put(&[info.channels, info.rows, info.speed, info.bpm, info.order_len, info.loop_order, info.volume, n as u8]);
            let title = s.title().as_bytes();
            let title = &title[..title.len().min(32)];
            sink.u8(title.len() as u8);
            sink.put(title);
            let ch = info.channels as usize;
            for row in &s.orders[..info.order_len as usize] {
                for &id in &row[..ch] {
                    sink.u8(if id == NO_PATTERN { NO_PATTERN } else { map[id as usize] });
                }
            }
            let rows = info.rows as usize;
            let mut at = start + SONG_FIXED + 1 + title.len() + info.order_len as usize * ch + 4 * n;
            let empty = [Cell::EMPTY; MAX_ROWS];
            for &id in &reps[..n] {
                sink.u32(at as u32);
                let mut c = CountSink::default();
                self.write_cells(si, s.pattern_cells(id).unwrap_or(&empty[..rows]), rows, &mut c);
                at += c.0;
            }
            for &id in &reps[..n] {
                self.write_cells(si, s.pattern_cells(id).unwrap_or(&empty[..rows]), rows, sink);
            }
        }

        fn sfx_body(&self, i: usize, sink: &mut dyn Sink) {
            let fx = self.sfx[i];
            let s = self.song(fx.song as usize);
            let info = s.info.sanitized();
            sink.put(&[info.rows, info.speed, info.bpm, fx.priority, info.volume, 0, 0, 0]);
            let empty = [Cell::EMPTY; MAX_ROWS];
            let rows = info.rows as usize;
            self.write_cells(fx.song as usize, s.pattern_cells(fx.pattern).unwrap_or(&empty[..rows]), rows, sink);
        }

        fn inst_item(&self, i: usize, sink: &mut dyn Sink) {
            let (a, b) = self.insts[i];
            codec::write_instrument(&self.remapped(a as usize, &self.song(a as usize).instruments[b as usize]), sink);
        }

        fn wave_item(&self, i: usize, sink: &mut dyn Sink) {
            let (a, b) = self.waves[i];
            let w = self.song(a as usize).wave(b);
            sink.u16(w.len() as u16);
            sink.put(w);
        }

        fn sample_item(&self, i: usize, at: usize, sink: &mut dyn Sink) {
            let (a, b) = self.samples[i];
            if let Some((info, data)) = self.song(a as usize).sample(b) {
                codec::write_sample_header(info, sink);
                if (at + codec::SAMPLE_HEADER) % 2 == 1 {
                    sink.u8(0);
                }
                sink.put(data);
            }
        }

        fn size(f: impl Fn(&mut dyn Sink)) -> usize {
            let mut c = CountSink::default();
            f(&mut c);
            c.0
        }

        /// Everything after the 16-byte prefix (length and CRC).
        fn body(&self, sink: &mut dyn Sink) {
            let music: [usize; MAX_SONGS] = {
                let mut m = [0; MAX_SONGS];
                for (k, i) in self.music_songs().enumerate() {
                    m[k] = i;
                }
                m
            };
            let music_count = self.music_songs().count();
            let counts = [self.inst_count, self.wave_count, self.sample_count, music_count, self.sfx_count];
            sink.put(&[music_count as u8, self.sfx_count as u8, self.inst_count as u8, self.wave_count as u8, self.sample_count as u8, 0, 0, 0]);
            let mut table = HEADER;
            let mut tables = [0usize; 5];
            for (t, &c) in tables.iter_mut().zip(counts.iter()) {
                *t = table;
                table += 4 * c;
            }
            for &t in &tables {
                sink.u32(t as u32);
            }
            // Item offsets, in item order.
            let mut at = table;
            for i in 0..self.inst_count {
                sink.u32(at as u32);
                at += Self::size(|s| self.inst_item(i, s));
            }
            for i in 0..self.wave_count {
                sink.u32(at as u32);
                at += Self::size(|s| self.wave_item(i, s));
            }
            for i in 0..self.sample_count {
                sink.u32(at as u32);
                let here = at;
                at += Self::size(|s| self.sample_item(i, here, s));
            }
            for &si in &music[..music_count] {
                sink.u32(at as u32);
                let here = at;
                at += Self::size(|s| self.song_body(si, here, s));
            }
            for i in 0..self.sfx_count {
                sink.u32(at as u32);
                at += Self::size(|s| self.sfx_body(i, s));
            }
            // Items.
            let mut at = table;
            for i in 0..self.inst_count {
                self.inst_item(i, sink);
            }
            at += (0..self.inst_count).map(|i| Self::size(|s| self.inst_item(i, s))).sum::<usize>();
            for i in 0..self.wave_count {
                self.wave_item(i, sink);
                at += Self::size(|s| self.wave_item(i, s));
            }
            for i in 0..self.sample_count {
                let here = at;
                self.sample_item(i, here, sink);
                at += Self::size(|s| self.sample_item(i, here, s));
            }
            for &si in &music[..music_count] {
                let here = at;
                self.song_body(si, here, sink);
                at += Self::size(|s| self.song_body(si, here, s));
            }
            for i in 0..self.sfx_count {
                self.sfx_body(i, sink);
            }
        }

        /// Total length and CRC.
        pub fn measure(&mut self) -> Result<(usize, u32)> {
            if !self.prepared {
                self.prepare()?;
            }
            struct Hash(Crc32, usize);
            impl Sink for Hash {
                fn put(&mut self, b: &[u8]) {
                    self.0.update(b);
                    self.1 += b.len();
                }
            }
            let mut h = Hash(Crc32::new(), 0);
            self.body(&mut h);
            Ok((h.1 + 16, h.0.value()))
        }

        fn prefix(total: usize, crc: u32, sink: &mut dyn Sink) {
            sink.put(&MAGIC);
            sink.u16(VERSION);
            sink.u16(0);
            sink.u32(total as u32);
            sink.u32(crc);
        }

        pub fn write(&mut self, sink: &mut dyn Sink) -> Result<Stats> {
            let (total, crc) = self.measure()?;
            Self::prefix(total, crc, sink);
            self.body(sink);
            Ok(self.stats(total))
        }

        /// Window of the stream from `start` (device export); `measure` first.
        pub fn write_window(&self, total: usize, crc: u32, window: &mut [u8], start: usize) -> usize {
            let mut w = WindowSink::new(window, start);
            Self::prefix(total, crc, &mut w);
            self.body(&mut w);
            w.filled
        }

        pub fn stats(&self, bytes: usize) -> Stats {
            let patterns = self.music_songs().map(|i| self.patterns(i).2).sum();
            let mut wave_warnings = 0;
            for si in 0..self.song_count {
                let identity = (0..MAX_WAVES).all(|w| self.wave_map[si][w] == UNUSED || self.wave_map[si][w] == w as u8);
                if identity {
                    continue;
                }
                let s = self.song(si);
                for id in 0..MAX_PATTERNS as u8 {
                    if let Some(c) = s.pattern_cells(id) {
                        wave_warnings += c.iter().flat_map(|c| c.fx).filter(|f| f.cmd == b'W').count();
                    }
                }
            }
            Stats {
                bytes,
                instruments: self.inst_count,
                waves: self.wave_count,
                samples: self.sample_count,
                patterns,
                wave_warnings,
            }
        }
    }

    impl Default for Builder<'_> {
        fn default() -> Self {
            Self::new()
        }
    }
}
