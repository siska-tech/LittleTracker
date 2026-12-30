//! Song data. [`SongView`] is what the sequencer reads; the editable
//! [`Song`] (feature `editor`) and the LTM1 view both implement it.
use crate::instrument::{Instrument, SampleInfo};

/// Cell note values. 1 = C-0 .. 108 = B-8.
pub const NOTE_NONE: u8 = 0;
pub const NOTE_MAX: u8 = 108;
pub const NOTE_OFF: u8 = 254;
pub const NOTE_CUT: u8 = 255;
/// Order entry for "no pattern" (the channel plays empty rows).
pub const NO_PATTERN: u8 = 0xff;
pub const NO_LOOP: u8 = 0xff;

pub const MAX_CHANNELS: usize = 8;
pub const MAX_ORDERS: usize = 128;
/// Pattern ids 0..=254.
pub const MAX_PATTERNS: usize = 255;
pub const MAX_ROWS: usize = 128;
pub const MIN_ROWS: usize = 1;
pub const MAX_INSTRUMENTS: usize = 64;
pub const MAX_WAVES: usize = 16;
pub const WAVE_MAX: usize = 256;
pub const MAX_SAMPLES: usize = 32;
pub const TEXT_LEN: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fx {
    /// ASCII command character `'0'..='9' | 'A'..='Z'`, or 0 for none.
    pub cmd: u8,
    pub param: u8,
}

impl Fx {
    pub const NONE: Self = Self { cmd: 0, param: 0 };
    pub const fn new(cmd: u8, param: u8) -> Self {
        Self { cmd, param }
    }
    pub const fn is_none(&self) -> bool {
        self.cmd == 0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// [`NOTE_NONE`], 1..=[`NOTE_MAX`], [`NOTE_OFF`] or [`NOTE_CUT`].
    pub note: u8,
    /// 0 = none, n = instrument n - 1.
    pub inst: u8,
    /// 0 = none, n = volume n - 1 (0..=64).
    pub vol: u8,
    pub fx: [Fx; 2],
}

impl Cell {
    pub const EMPTY: Self = Self { note: 0, inst: 0, vol: 0, fx: [Fx::NONE; 2] };
    pub fn is_empty(&self) -> bool {
        *self == Self::EMPTY
    }
    /// Note value of `note` (0 = C) in `octave`.
    pub const fn note_value(note: u8, octave: u8) -> u8 {
        let v = octave as u16 * 12 + note as u16 + 1;
        if v > NOTE_MAX as u16 { NOTE_MAX } else { v as u8 }
    }
}

/// Song-wide playback parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub channels: u8,
    pub rows: u8,
    /// Ticks per row (1..=31).
    pub speed: u8,
    /// Tempo; one tick lasts 2.5 / bpm seconds (32..=255).
    pub bpm: u8,
    pub order_len: u8,
    /// Order position to continue from after the last one, or [`NO_LOOP`].
    pub loop_order: u8,
    /// Global volume 0..=64.
    pub volume: u8,
}

impl Info {
    pub const DEFAULT: Self = Self { channels: 4, rows: 64, speed: 6, bpm: 125, order_len: 1, loop_order: 0, volume: 64 };

    /// Clamp every field into its valid range.
    pub fn sanitized(mut self) -> Self {
        self.channels = self.channels.clamp(1, MAX_CHANNELS as u8);
        self.rows = self.rows.clamp(MIN_ROWS as u8, MAX_ROWS as u8);
        self.speed = self.speed.clamp(1, 31);
        self.bpm = self.bpm.max(32);
        self.order_len = self.order_len.clamp(1, MAX_ORDERS as u8);
        if self.loop_order != NO_LOOP && self.loop_order >= self.order_len {
            self.loop_order = 0;
        }
        self.volume = self.volume.min(64);
        self
    }
}

/// Read access used by the sequencer and voices.
pub trait SongView {
    fn info(&self) -> Info;
    /// Pattern id for `channel` at order position `pos`, or [`NO_PATTERN`].
    fn order(&self, pos: u8, channel: u8) -> u8;
    /// `row` of pattern `pattern` (empty when absent or out of range).
    fn cell(&self, pattern: u8, row: u8) -> Cell;
    fn instrument(&self, index: u8) -> Option<&Instrument>;
    /// Signed 8-bit wavetable samples (empty when absent).
    fn wave(&self, index: u8) -> &[u8];
    /// Sample header and its frames (bytes as described by the header).
    fn sample(&self, index: u8) -> Option<(&SampleInfo, &[u8])>;
}

/// A song with nothing in it (silence); handy for SFX-only banks.
pub struct EmptyView;

impl SongView for EmptyView {
    fn info(&self) -> Info {
        Info::DEFAULT
    }
    fn order(&self, _: u8, _: u8) -> u8 {
        NO_PATTERN
    }
    fn cell(&self, _: u8, _: u8) -> Cell {
        Cell::EMPTY
    }
    fn instrument(&self, _: u8) -> Option<&Instrument> {
        None
    }
    fn wave(&self, _: u8) -> &[u8] {
        &[]
    }
    fn sample(&self, _: u8) -> Option<(&SampleInfo, &[u8])> {
        None
    }
}

#[cfg(feature = "editor")]
pub use editor::*;

#[cfg(feature = "editor")]
mod editor {
    use super::*;

    pub const POOL_CELLS: usize = 8192;
    pub const SAMPLE_BANK: usize = 49_152;
    const FREE: u16 = 0xffff;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum EditError {
        /// The pattern pool has no room for another pattern.
        PoolFull,
        /// The sample bank has no room.
        BankFull,
        OutOfRange,
    }

    /// Editable song with fixed capacity. A pattern takes pool space only
    /// once a cell in it is written; every pattern has `info.rows` rows.
    /// About 125 KiB: keep it in a static (XAP) or a Box (host).
    ///
    /// Invariant relied on by the XAP: every field is an integer, a bool, a
    /// byte array or an enum with a 0 variant, so all-zero memory is a valid
    /// `Song` (it can live in .bss and be set up with [`Song::clear`]).
    /// Keep it that way: no references, Options with niches or NonZero.
    pub struct Song {
        pub title: [u8; TEXT_LEN],
        pub author: [u8; TEXT_LEN],
        pub info: Info,
        pub orders: [[u8; MAX_CHANNELS]; MAX_ORDERS],
        /// Pool slot of each pattern id, or FREE.
        slot_of: [u16; MAX_PATTERNS],
        /// Pattern id that owns each slot.
        owner: [u8; MAX_PATTERNS],
        used_slots: u16,
        cells: [Cell; POOL_CELLS],
        pub instruments: [Instrument; MAX_INSTRUMENTS],
        pub waves: [[u8; WAVE_MAX]; MAX_WAVES],
        /// 0 = unused, else 32/64/128/256.
        pub wave_len: [u16; MAX_WAVES],
        pub samples: [SampleInfo; MAX_SAMPLES],
        pub bank: [u8; SAMPLE_BANK],
        pub bank_used: u32,
    }

    impl Song {
        pub const fn new() -> Self {
            Self {
                title: [0; TEXT_LEN],
                author: [0; TEXT_LEN],
                info: Info::DEFAULT,
                orders: [[NO_PATTERN; MAX_CHANNELS]; MAX_ORDERS],
                slot_of: [FREE; MAX_PATTERNS],
                owner: [0; MAX_PATTERNS],
                used_slots: 0,
                cells: [Cell::EMPTY; POOL_CELLS],
                instruments: [Instrument::EMPTY; MAX_INSTRUMENTS],
                waves: [[0; WAVE_MAX]; MAX_WAVES],
                wave_len: [0; MAX_WAVES],
                samples: [SampleInfo::EMPTY; MAX_SAMPLES],
                bank: [0; SAMPLE_BANK],
                bank_used: 0,
            }
        }

        /// A new empty song in place (no large temporary on the stack).
        pub fn clear(&mut self) {
            self.title = [0; TEXT_LEN];
            self.author = [0; TEXT_LEN];
            self.info = Info::DEFAULT;
            self.orders = [[NO_PATTERN; MAX_CHANNELS]; MAX_ORDERS];
            self.slot_of = [FREE; MAX_PATTERNS];
            self.owner = [0; MAX_PATTERNS];
            self.used_slots = 0;
            self.cells.fill(Cell::EMPTY);
            self.instruments.fill(Instrument::EMPTY);
            for w in &mut self.waves {
                w.fill(0);
            }
            self.wave_len = [0; MAX_WAVES];
            self.samples.fill(SampleInfo::EMPTY);
            self.bank.fill(0);
            self.bank_used = 0;
        }

        /// A new song with the default layout: order 0 plays patterns 0..channels.
        pub fn init_default(&mut self) {
            self.clear();
            for ch in 0..MAX_CHANNELS {
                self.orders[0][ch] = ch as u8;
            }
        }

        pub fn text(bytes: &[u8; TEXT_LEN]) -> &str {
            let end = bytes.iter().position(|&b| b == 0).unwrap_or(TEXT_LEN);
            core::str::from_utf8(&bytes[..end]).unwrap_or("")
        }

        pub fn set_text(dst: &mut [u8; TEXT_LEN], text: &str) {
            *dst = [0; TEXT_LEN];
            // Keep whole UTF-8 scalars only.
            let mut n = 0;
            for c in text.chars() {
                let mut buf = [0; 4];
                let s = c.encode_utf8(&mut buf);
                if n + s.len() > TEXT_LEN {
                    break;
                }
                dst[n..n + s.len()].copy_from_slice(s.as_bytes());
                n += s.len();
            }
        }

        pub fn title(&self) -> &str {
            Self::text(&self.title)
        }
        pub fn author(&self) -> &str {
            Self::text(&self.author)
        }

        pub fn rows(&self) -> usize {
            usize::from(self.info.rows)
        }

        /// Patterns that fit in the pool at the current row count.
        pub fn pool_slots(&self) -> usize {
            (POOL_CELLS / self.rows()).min(MAX_PATTERNS)
        }

        pub fn used_patterns(&self) -> usize {
            usize::from(self.used_slots)
        }

        pub fn has_pattern(&self, id: u8) -> bool {
            (id as usize) < MAX_PATTERNS && self.slot_of[id as usize] != FREE
        }

        pub fn pattern_cells(&self, id: u8) -> Option<&[Cell]> {
            let slot = *self.slot_of.get(id as usize)?;
            if slot == FREE {
                return None;
            }
            let start = slot as usize * self.rows();
            Some(&self.cells[start..start + self.rows()])
        }

        /// Writable cells of pattern `id`, allocating it on first use.
        pub fn pattern_mut(&mut self, id: u8) -> Result<&mut [Cell], EditError> {
            let index = id as usize;
            if index >= MAX_PATTERNS {
                return Err(EditError::OutOfRange);
            }
            if self.slot_of[index] == FREE {
                if usize::from(self.used_slots) >= self.pool_slots() {
                    return Err(EditError::PoolFull);
                }
                let slot = self.used_slots;
                self.slot_of[index] = slot;
                self.owner[slot as usize] = id;
                self.used_slots += 1;
                let start = slot as usize * self.rows();
                let rows = self.rows();
                self.cells[start..start + rows].fill(Cell::EMPTY);
            }
            let start = self.slot_of[index] as usize * self.rows();
            let rows = self.rows();
            Ok(&mut self.cells[start..start + rows])
        }

        pub fn set_cell(&mut self, id: u8, row: usize, cell: Cell) -> Result<(), EditError> {
            if row >= self.rows() {
                return Err(EditError::OutOfRange);
            }
            if cell.is_empty() && !self.has_pattern(id) {
                return Ok(());
            }
            self.pattern_mut(id)?[row] = cell;
            Ok(())
        }

        /// Free pattern `id`; the last slot moves into the hole (compact pool).
        pub fn free_pattern(&mut self, id: u8) {
            let Some(&slot) = self.slot_of.get(id as usize) else { return };
            if slot == FREE {
                return;
            }
            let last = self.used_slots - 1;
            let rows = self.rows();
            if slot != last {
                let (dst, src) = (slot as usize * rows, last as usize * rows);
                self.cells.copy_within(src..src + rows, dst);
                let moved = self.owner[last as usize];
                self.owner[slot as usize] = moved;
                self.slot_of[moved as usize] = slot;
            }
            self.slot_of[id as usize] = FREE;
            self.used_slots = last;
        }

        /// Free every pattern whose cells are all empty.
        pub fn compact(&mut self) {
            for id in 0..MAX_PATTERNS as u8 {
                if self.pattern_cells(id).is_some_and(|c| c.iter().all(Cell::is_empty)) {
                    self.free_pattern(id);
                }
            }
        }

        /// Change rows per pattern, keeping the first rows of every pattern.
        pub fn set_rows(&mut self, rows: u8) -> Result<(), EditError> {
            let new = usize::from(rows.clamp(MIN_ROWS as u8, MAX_ROWS as u8));
            let old = self.rows();
            if new == old {
                return Ok(());
            }
            let used = usize::from(self.used_slots);
            if used * new > POOL_CELLS {
                return Err(EditError::PoolFull);
            }
            if new < old {
                for slot in 0..used {
                    self.cells.copy_within(slot * old..slot * old + new, slot * new);
                }
            } else {
                for slot in (0..used).rev() {
                    self.cells.copy_within(slot * old..slot * old + old, slot * new);
                    self.cells[slot * new + old..slot * new + new].fill(Cell::EMPTY);
                }
            }
            self.cells[used * new..].fill(Cell::EMPTY);
            self.info.rows = new as u8;
            Ok(())
        }

        /// Lowest pattern id that is free and not referenced by the order list.
        pub fn unused_pattern_id(&self) -> Option<u8> {
            (0..MAX_PATTERNS as u8).find(|&id| {
                !self.has_pattern(id)
                    && !self.orders[..usize::from(self.info.order_len)].iter().any(|row| row.contains(&id))
            })
        }

        pub fn copy_pattern(&mut self, from: u8, to: u8) -> Result<(), EditError> {
            if from == to {
                return Ok(());
            }
            if !self.has_pattern(from) {
                self.free_pattern(to);
                return Ok(());
            }
            // Allocation appends a slot, so `from` keeps its slot.
            self.pattern_mut(to)?;
            let rows = self.rows();
            let src = self.slot_of[from as usize] as usize * rows;
            let dst = self.slot_of[to as usize] as usize * rows;
            self.cells.copy_within(src..src + rows, dst);
            Ok(())
        }

        /// Highest used instrument + 1.
        pub fn instrument_count(&self) -> usize {
            self.instruments.iter().rposition(|i| *i != Instrument::EMPTY).map_or(0, |i| i + 1)
        }

        pub fn wave_count(&self) -> usize {
            self.wave_len.iter().rposition(|&l| l != 0).map_or(0, |i| i + 1)
        }

        pub fn sample_count(&self) -> usize {
            self.samples.iter().rposition(|s| s.frames != 0).map_or(0, |i| i + 1)
        }

        pub fn set_wave(&mut self, index: usize, data: &[i8]) -> Result<(), EditError> {
            let len = data.len();
            if index >= MAX_WAVES || !matches!(len, 32 | 64 | 128 | 256) {
                return Err(EditError::OutOfRange);
            }
            for (d, &s) in self.waves[index].iter_mut().zip(data) {
                *d = s as u8;
            }
            self.wave_len[index] = len as u16;
            Ok(())
        }

        /// Append sample frames (raw bytes in the header's format).
        pub fn add_sample(&mut self, index: usize, mut info: SampleInfo, data: &[u8]) -> Result<(), EditError> {
            if index >= MAX_SAMPLES {
                return Err(EditError::OutOfRange);
            }
            let need = info.bytes() as usize;
            if data.len() < need {
                return Err(EditError::OutOfRange);
            }
            // Keep 16-bit frames aligned for readers that slice by two.
            let start = (self.bank_used as usize + 1) & !1;
            if start + need > SAMPLE_BANK {
                return Err(EditError::BankFull);
            }
            self.bank[start..start + need].copy_from_slice(&data[..need]);
            info.offset = start as u32;
            self.samples[index] = info;
            self.bank_used = (start + need) as u32;
            Ok(())
        }

        /// Remove sample `index` and close the gap in the bank.
        pub fn remove_sample(&mut self, index: usize) {
            let Some(info) = self.samples.get(index).copied() else { return };
            if info.frames == 0 {
                return;
            }
            let (start, len) = (info.offset as usize, info.bytes() as usize);
            let end = (start + len).min(self.bank_used as usize);
            // Shift by an even amount so 16-bit samples stay aligned.
            let gap = (end - start) & !1;
            if gap != 0 {
                self.bank.copy_within(start + gap..self.bank_used as usize, start);
                for s in &mut self.samples {
                    if s.frames != 0 && s.offset as usize > start {
                        s.offset -= gap as u32;
                    }
                }
                self.bank_used -= gap as u32;
            }
            self.samples[index] = SampleInfo::EMPTY;
        }

        /// Replace a sample's frames in place (same byte length or shorter).
        pub fn sample_frames_mut(&mut self, index: usize) -> Option<&mut [u8]> {
            let info = self.samples.get(index)?;
            if info.frames == 0 {
                return None;
            }
            let (start, len) = (info.offset as usize, info.bytes() as usize);
            self.bank.get_mut(start..start + len)
        }
    }

    impl Default for Song {
        fn default() -> Self {
            Self::new()
        }
    }

    impl SongView for Song {
        fn info(&self) -> Info {
            self.info
        }
        fn order(&self, pos: u8, channel: u8) -> u8 {
            if pos >= self.info.order_len || channel as usize >= MAX_CHANNELS {
                return NO_PATTERN;
            }
            self.orders[pos as usize][channel as usize]
        }
        fn cell(&self, pattern: u8, row: u8) -> Cell {
            self.pattern_cells(pattern).and_then(|c| c.get(row as usize).copied()).unwrap_or(Cell::EMPTY)
        }
        fn instrument(&self, index: u8) -> Option<&Instrument> {
            self.instruments.get(index as usize)
        }
        fn wave(&self, index: u8) -> &[u8] {
            match self.wave_len.get(index as usize) {
                Some(&len) if len != 0 => &self.waves[index as usize][..len as usize],
                _ => &[],
            }
        }
        fn sample(&self, index: u8) -> Option<(&SampleInfo, &[u8])> {
            let info = self.samples.get(index as usize)?;
            if info.frames == 0 {
                return None;
            }
            let start = info.offset as usize;
            let data = self.bank.get(start..start + info.bytes() as usize)?;
            Some((info, data))
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        extern crate std;
        use std::boxed::Box;

        fn song() -> Box<Song> {
            let mut s = Box::new(Song::new());
            s.init_default();
            s
        }

        #[test]
        fn patterns_allocate_on_write_and_compact_on_free() {
            let mut s = song();
            assert_eq!(s.used_patterns(), 0);
            let c = Cell { note: 49, inst: 1, ..Cell::EMPTY };
            s.set_cell(3, 5, c).unwrap();
            s.set_cell(7, 0, c).unwrap();
            s.set_cell(9, 63, c).unwrap();
            assert_eq!(s.used_patterns(), 3);
            assert_eq!(s.cell(3, 5), c);
            s.free_pattern(3);
            assert_eq!(s.used_patterns(), 2);
            assert_eq!(s.cell(3, 5), Cell::EMPTY);
            assert_eq!(s.cell(9, 63), c);
            assert_eq!(s.cell(7, 0), c);
        }

        #[test]
        fn pool_full_is_reported() {
            let mut s = song();
            s.set_rows(128).unwrap();
            let c = Cell { note: 1, ..Cell::EMPTY };
            for id in 0..64 {
                s.set_cell(id, 0, c).unwrap();
            }
            assert_eq!(s.set_cell(64, 0, c), Err(EditError::PoolFull));
            // Shrinking rows makes room.
            s.set_rows(64).unwrap();
            s.set_cell(64, 0, c).unwrap();
            assert_eq!(s.cell(10, 0), c);
            assert_eq!(s.set_rows(128), Err(EditError::PoolFull));
        }

        #[test]
        fn row_resize_keeps_data() {
            let mut s = song();
            for id in 0..10u8 {
                for row in 0..64 {
                    s.set_cell(id, row, Cell { note: id + 1, vol: row as u8 + 1, ..Cell::EMPTY }).unwrap();
                }
            }
            s.set_rows(128).unwrap();
            for id in 0..10u8 {
                assert_eq!(s.cell(id, 63).vol, 64);
                assert!(s.cell(id, 64).is_empty());
            }
            s.set_rows(16).unwrap();
            for id in 0..10u8 {
                assert_eq!(s.cell(id, 15), Cell { note: id + 1, vol: 16, ..Cell::EMPTY });
            }
        }

        #[test]
        fn samples_pack_and_unpack() {
            let mut s = song();
            let a = SampleInfo { frames: 100, ..SampleInfo::EMPTY };
            let b = SampleInfo { frames: 50, sixteen: true, ..SampleInfo::EMPTY };
            s.add_sample(0, a, &[1; 100]).unwrap();
            s.add_sample(1, b, &[2; 100]).unwrap();
            assert_eq!(s.samples[1].offset, 100);
            s.remove_sample(0);
            assert_eq!(s.samples[1].offset, 0);
            assert_eq!(s.sample(1).unwrap().1, &[2; 100][..]);
            assert!(s.sample(0).is_none());
        }
    }
}
