//! Fixed-capacity undo/redo. Each entry restores one location; entries
//! that belong to one user action share a group number. Instrument and
//! wave edits keep a small ring of snapshots. Nothing allocates.
use littletracker_engine::song::{Cell, Info, Song, MAX_WAVES, WAVE_MAX};
use littletracker_engine::Instrument;

pub const ENTRIES: usize = 512;
const SNAP_INST: usize = 6;
const SNAP_WAVE: usize = 3;

#[derive(Clone, Copy)]
pub enum Target {
    Cell { pat: u8, row: u8, cell: Cell },
    Order { pos: u8, ch: u8, id: u8 },
    Info(Info),
    Inst { index: u8, snap: u8 },
    Wave { index: u8, snap: u8, len: u16 },
    Empty,
}

#[derive(Clone, Copy)]
struct Entry {
    group: u16,
    target: Target,
}

const EMPTY: Entry = Entry { group: 0, target: Target::Empty };

/// One direction (undo or redo) as a ring.
struct Ring {
    e: [Entry; ENTRIES],
    head: usize,
    len: usize,
}

impl Ring {
    const fn new() -> Self {
        Self { e: [EMPTY; ENTRIES], head: 0, len: 0 }
    }
    fn push(&mut self, e: Entry) {
        self.e[self.head] = e;
        self.head = (self.head + 1) % ENTRIES;
        self.len = (self.len + 1).min(ENTRIES);
    }
    fn top(&self) -> Option<Entry> {
        (self.len > 0).then(|| self.e[(self.head + ENTRIES - 1) % ENTRIES])
    }
    fn pop(&mut self) -> Option<Entry> {
        let t = self.top()?;
        self.head = (self.head + ENTRIES - 1) % ENTRIES;
        self.len -= 1;
        Some(t)
    }
    fn clear(&mut self) {
        self.len = 0;
    }
}

pub struct Undo {
    undo: Ring,
    redo: Ring,
    group: u16,
    open: bool,
    insts: [Instrument; SNAP_INST],
    inst_next: u8,
    waves: [[u8; WAVE_MAX]; SNAP_WAVE],
    wave_next: u8,
}

impl Undo {
    pub const fn new() -> Self {
        Self {
            undo: Ring::new(),
            redo: Ring::new(),
            group: 1,
            open: false,
            insts: [Instrument::EMPTY; SNAP_INST],
            inst_next: 0,
            waves: [[0; WAVE_MAX]; SNAP_WAVE],
            wave_next: 0,
        }
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    pub fn can_undo(&self) -> bool {
        self.undo.len > 0
    }
    pub fn can_redo(&self) -> bool {
        self.redo.len > 0
    }
    pub fn depth(&self) -> usize {
        self.undo.len
    }

    /// Start a user action; following records join one group.
    pub fn begin(&mut self) {
        self.group = self.group.wrapping_add(1).max(1);
        self.open = true;
        self.redo.clear();
    }

    pub fn end(&mut self) {
        self.open = false;
    }

    fn record(&mut self, target: Target) {
        if !self.open {
            self.begin();
            self.undo.push(Entry { group: self.group, target });
            self.open = false;
        } else {
            self.undo.push(Entry { group: self.group, target });
        }
    }

    pub fn cell(&mut self, song: &Song, pat: u8, row: u8) {
        let cell = song.pattern_cells(pat).and_then(|c| c.get(row as usize).copied()).unwrap_or(Cell::EMPTY);
        self.record(Target::Cell { pat, row, cell });
    }
    pub fn order(&mut self, song: &Song, pos: u8, ch: u8) {
        self.record(Target::Order { pos, ch, id: song.orders[pos as usize][ch as usize] });
    }
    pub fn info(&mut self, song: &Song) {
        self.record(Target::Info(song.info));
    }
    pub fn instrument(&mut self, song: &Song, index: u8) {
        let snap = self.inst_next;
        self.inst_next = (self.inst_next + 1) % SNAP_INST as u8;
        self.insts[snap as usize] = song.instruments[index as usize];
        // A snapshot that is overwritten invalidates older entries using it.
        self.record(Target::Inst { index, snap });
    }
    pub fn wave(&mut self, song: &Song, index: u8) {
        if index as usize >= MAX_WAVES {
            return;
        }
        let snap = self.wave_next;
        self.wave_next = (self.wave_next + 1) % SNAP_WAVE as u8;
        self.waves[snap as usize] = song.waves[index as usize];
        self.record(Target::Wave { index, snap, len: song.wave_len[index as usize] });
    }

    /// Capture the current value at `t`'s location (for the other ring).
    fn current(&mut self, song: &Song, t: Target, slots: &mut (u8, u8)) -> Target {
        match t {
            Target::Cell { pat, row, .. } => Target::Cell {
                pat,
                row,
                cell: song.pattern_cells(pat).and_then(|c| c.get(row as usize).copied()).unwrap_or(Cell::EMPTY),
            },
            Target::Order { pos, ch, .. } => Target::Order { pos, ch, id: song.orders[pos as usize][ch as usize] },
            Target::Info(_) => Target::Info(song.info),
            Target::Inst { index, snap } => {
                // Swap: keep the current state in the same snapshot slot.
                let _ = slots;
                Target::Inst { index, snap }
            }
            Target::Wave { index, snap, .. } => Target::Wave { index, snap, len: song.wave_len[index as usize] },
            Target::Empty => Target::Empty,
        }
    }

    fn apply(&mut self, song: &mut Song, t: Target) {
        match t {
            Target::Cell { pat, row, cell } => {
                let _ = song.set_cell(pat, row as usize, cell);
            }
            Target::Order { pos, ch, id } => song.orders[pos as usize][ch as usize] = id,
            Target::Info(i) => song.info = i,
            Target::Inst { index, snap } => {
                core::mem::swap(&mut song.instruments[index as usize], &mut self.insts[snap as usize]);
            }
            Target::Wave { index, snap, len } => {
                core::mem::swap(&mut song.waves[index as usize], &mut self.waves[snap as usize]);
                song.wave_len[index as usize] = len;
            }
            Target::Empty => {}
        }
    }

    fn step(&mut self, song: &mut Song, redo: bool) -> bool {
        let src = if redo { &self.redo } else { &self.undo };
        let Some(top) = src.top() else { return false };
        let group = top.group;
        let mut slots = (0, 0);
        loop {
            let src = if redo { &mut self.redo } else { &mut self.undo };
            match src.top() {
                Some(e) if e.group == group => {
                    let e = src.pop().unwrap();
                    let back = self.current(song, e.target, &mut slots);
                    self.apply(song, e.target);
                    let dst = if redo { &mut self.undo } else { &mut self.redo };
                    dst.push(Entry { group, target: back });
                }
                _ => break,
            }
        }
        self.open = false;
        true
    }

    pub fn undo(&mut self, song: &mut Song) -> bool {
        self.step(song, false)
    }
    pub fn redo(&mut self, song: &mut Song) -> bool {
        self.step(song, true)
    }
}

/// Block clipboard: up to 8 channels x 128 rows.
/// Block clipboard: up to [`Clip::CELLS`] cells, e.g. 8 channels x 64 rows
/// or 4 channels x 128 rows (one whole 128-row pattern per channel).
pub struct Clip {
    pub cells: [Cell; Clip::CELLS],
    pub chans: u8,
    pub rows: u8,
}

impl Clip {
    pub const CELLS: usize = 512;

    pub const fn new() -> Self {
        Self { cells: [Cell::EMPTY; Self::CELLS], chans: 0, rows: 0 }
    }
    pub fn is_empty(&self) -> bool {
        self.chans == 0 || self.rows == 0
    }
    /// Size the clipboard for a block; the row count shrinks to fit.
    /// Returns false when rows had to be cut.
    pub fn shape(&mut self, chans: u8, rows: u8) -> bool {
        let chans = chans.clamp(1, 8);
        let fit = (Self::CELLS / chans as usize).min(255) as u8;
        self.chans = chans;
        self.rows = rows.min(fit);
        self.rows == rows
    }
    pub fn get(&self, ch: usize, row: usize) -> Cell {
        self.cells[ch * self.rows as usize + row]
    }
    pub fn set(&mut self, ch: usize, row: usize, c: Cell) {
        self.cells[ch * self.rows as usize + row] = c;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::boxed::Box;

    #[test]
    fn undo_redo_groups() {
        let mut s = Box::new(Song::new());
        s.init_default();
        let mut u = Box::new(Undo::new());
        let c = Cell { note: 49, inst: 1, ..Cell::EMPTY };
        u.begin();
        for row in 0..4 {
            u.cell(&s, 0, row);
            s.set_cell(0, row as usize, c).unwrap();
        }
        u.end();
        u.cell(&s, 0, 10);
        s.set_cell(0, 10, c).unwrap();
        assert!(u.undo(&mut s));
        assert_eq!(s.pattern_cells(0).unwrap()[10], Cell::EMPTY);
        assert_eq!(s.pattern_cells(0).unwrap()[3], c);
        assert!(u.undo(&mut s));
        assert!(s.pattern_cells(0).unwrap()[..4].iter().all(|x| *x == Cell::EMPTY));
        assert!(!u.undo(&mut s));
        assert!(u.redo(&mut s));
        assert!(s.pattern_cells(0).unwrap()[..4].iter().all(|x| *x == c));
        assert!(u.redo(&mut s));
        assert_eq!(s.pattern_cells(0).unwrap()[10], c);
    }

    #[test]
    fn instrument_snapshot_swaps() {
        let mut s = Box::new(Song::new());
        let mut u = Box::new(Undo::new());
        s.instruments[0].volume = 10;
        u.instrument(&s, 0);
        s.instruments[0].volume = 50;
        u.undo(&mut s);
        assert_eq!(s.instruments[0].volume, 10);
        u.redo(&mut s);
        assert_eq!(s.instruments[0].volume, 50);
    }
}
