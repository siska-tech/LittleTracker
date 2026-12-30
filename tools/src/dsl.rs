//! A small text notation for writing patterns in Rust source, used by the
//! demo song generators. One whitespace-separated token per step:
//!
//! ```text
//! .        empty step            C4  D#4  Eb3   note (octave 0..8)
//! =        note off              ^          note cut
//! /N       following tokens each span N rows (default 1)
//! |        ignored (bar line, for readability)
//! C4,v40   volume 40 (decimal 0..64)    C4,i3   instrument 3 (0-based)
//! C4,A04   effect A04 (command char + two hex digits); up to two per cell
//! ,A04     effect without a note
//! ```
use littletracker_engine::song::{Cell, Fx, NOTE_CUT, NOTE_OFF, NO_PATTERN, Song};
use littletracker_engine::{Info, Instrument};

/// Parse a note name such as `C4`, `F#2`, `Bb3` into a cell note value.
pub fn note(text: &str) -> Option<u8> {
    let b = text.as_bytes();
    let base: i32 = match b.first()? {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => return None,
    };
    let (acc, rest) = match b.get(1) {
        Some(b'#') => (1, &text[2..]),
        Some(b'b') => (-1, &text[2..]),
        _ => (0, &text[1..]),
    };
    let oct: i32 = rest.parse().ok()?;
    let v = oct * 12 + base + acc + 1;
    (1..=108).contains(&v).then_some(v as u8)
}

fn hex(s: &str) -> Option<u8> {
    u8::from_str_radix(s, 16).ok()
}

/// Parse a pattern text into `rows` cells; `inst` (0-based) is attached to
/// every note that names no instrument of its own.
pub fn parse(text: &str, rows: usize, inst: Option<u8>) -> Vec<Cell> {
    let mut cells = vec![Cell::EMPTY; rows];
    let mut row = 0usize;
    let mut step = 1usize;
    for tok in text.split_whitespace() {
        if tok == "|" {
            continue;
        }
        if let Some(n) = tok.strip_prefix('/') {
            step = n.parse().unwrap_or_else(|_| panic!("bad step {tok}"));
            continue;
        }
        assert!(row < rows, "pattern overflows {rows} rows at {tok:?} in {text:?}");
        let mut c = Cell::EMPTY;
        let mut parts = tok.split(',');
        let head = parts.next().unwrap_or("");
        match head {
            "." | "" => {}
            "=" => c.note = NOTE_OFF,
            "^" => c.note = NOTE_CUT,
            n => {
                c.note = note(n).unwrap_or_else(|| panic!("bad note {n:?} in {text:?}"));
                if let Some(i) = inst {
                    c.inst = i + 1;
                }
            }
        }
        let mut fx = 0;
        for p in parts {
            if let Some(v) = p.strip_prefix('v') {
                let v: u8 = v.parse().expect("volume");
                c.vol = v.min(64) + 1;
            } else if let Some(i) = p.strip_prefix('i') {
                let i: u8 = i.parse().expect("instrument");
                c.inst = i + 1;
            } else {
                assert!(p.len() == 3 && fx < 2, "bad effect {p:?} in {text:?}");
                c.fx[fx] = Fx::new(p.as_bytes()[0], hex(&p[1..]).expect("effect param"));
                fx += 1;
            }
        }
        cells[row] = c;
        row += step;
    }
    cells
}

/// Chord: root note plus intervals in semitones.
#[derive(Clone, Copy, Debug)]
pub struct Chord {
    pub root: u8,
    pub tones: [i8; 4],
    pub len: usize,
}

impl Chord {
    /// `Am`, `F`, `G7`, `Cmaj7`, `Dm7`, `Esus4`, `Asus2`, `E5` at `octave`.
    pub fn parse(name: &str, octave: i32) -> Self {
        let split = if name.len() > 1 && matches!(name.as_bytes()[1], b'#' | b'b') { 2 } else { 1 };
        let root = note(&format!("{}{}", &name[..split], octave)).expect("chord root");
        let (tones, len): ([i8; 4], usize) = match &name[split..] {
            "" => ([0, 4, 7, 0], 3),
            "m" => ([0, 3, 7, 0], 3),
            "7" => ([0, 4, 7, 10], 4),
            "m7" => ([0, 3, 7, 10], 4),
            "maj7" => ([0, 4, 7, 11], 4),
            "sus2" => ([0, 2, 7, 0], 3),
            "sus4" => ([0, 5, 7, 0], 3),
            "5" => ([0, 7, 12, 0], 3),
            "add9" => ([0, 4, 7, 14], 4),
            "m9" => ([0, 3, 7, 14], 4),
            q => panic!("chord quality {q:?}"),
        };
        Self { root, tones, len }
    }
    pub fn tone(&self, i: usize) -> u8 {
        let oct = (i / self.len) as i32 * 12;
        (self.root as i32 + self.tones[i % self.len] as i32 + oct).clamp(1, 108) as u8
    }
    /// Arpeggio effect parameter (0xy) from the 2nd and 3rd chord tones.
    pub fn arp_param(&self) -> u8 {
        ((self.tones[1].clamp(0, 15) as u8) << 4) | self.tones[2].clamp(0, 15) as u8
    }
}

pub fn chords(names: &str, octave: i32) -> Vec<Chord> {
    names.split_whitespace().map(|n| Chord::parse(n, octave)).collect()
}

/// Builds a song: instruments, one column per (order, channel).
pub struct Writer<'a> {
    pub song: &'a mut Song,
    next: u8,
}

impl<'a> Writer<'a> {
    pub fn new(song: &'a mut Song, title: &str, author: &str, info: Info) -> Self {
        song.clear();
        Song::set_text(&mut song.title, title);
        Song::set_text(&mut song.author, author);
        song.info = info.sanitized();
        song.info.order_len = 1;
        littletracker_engine::presets::install_waves(song);
        Self { song, next: 0 }
    }

    pub fn rows(&self) -> usize {
        self.song.info.rows as usize
    }

    pub fn instrument(&mut self, index: usize, inst: Instrument) {
        self.song.instruments[index] = inst;
    }

    /// Store a column and return its pattern id (identical columns share one).
    pub fn column(&mut self, cells: &[Cell]) -> u8 {
        if cells.iter().all(Cell::is_empty) {
            return NO_PATTERN;
        }
        for id in 0..self.next {
            if self.song.pattern_cells(id) == Some(cells) {
                return id;
            }
        }
        let id = self.next;
        self.song.pattern_mut(id).expect("pattern pool").copy_from_slice(cells);
        self.next += 1;
        id
    }

    pub fn text(&mut self, text: &str, inst: u8) -> u8 {
        let cells = parse(text, self.rows(), Some(inst));
        self.column(&cells)
    }

    /// Append one order position playing `ids` (one per channel).
    pub fn order(&mut self, ids: &[u8]) {
        let pos = self.count();
        for (c, &id) in ids.iter().enumerate() {
            self.song.orders[pos][c] = id;
        }
        self.song.info.order_len = (pos + 1) as u8;
    }

    fn count(&self) -> usize {
        // order_len starts at 1 with an empty first row.
        if self.song.info.order_len == 1 && self.song.orders[0].iter().all(|&p| p == NO_PATTERN) {
            0
        } else {
            self.song.info.order_len as usize
        }
    }

    pub fn loop_to(&mut self, order: u8) {
        self.song.info.loop_order = order;
    }

    pub fn patterns(&self) -> u8 {
        self.next
    }
}

/// Cells from a closure called once per row.
pub fn build(rows: usize, mut f: impl FnMut(usize) -> Cell) -> Vec<Cell> {
    (0..rows).map(&mut f).collect()
}

pub fn n(note: u8, inst: u8) -> Cell {
    Cell { note, inst: inst + 1, ..Cell::EMPTY }
}

pub fn nv(note: u8, inst: u8, vol: u8) -> Cell {
    Cell { note, inst: inst + 1, vol: vol.min(64) + 1, ..Cell::EMPTY }
}

pub fn with_fx(mut c: Cell, cmd: u8, param: u8) -> Cell {
    let slot = if c.fx[0].is_none() { 0 } else { 1 };
    c.fx[slot] = Fx::new(cmd, param);
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes() {
        assert_eq!(note("C0"), Some(1));
        assert_eq!(note("A4"), Some(58));
        assert_eq!(note("Bb3"), Some(47));
        assert_eq!(note("C#4"), Some(50));
        assert_eq!(note("H4"), None);
    }

    #[test]
    fn parse_tokens() {
        let c = parse("C4 . = /2 D4,v32 ,A04 | E4,i3,E91", 8, Some(1));
        assert_eq!(c[0].note, 49);
        assert_eq!(c[0].inst, 2);
        assert_eq!(c[2].note, NOTE_OFF);
        assert_eq!(c[3].vol, 33);
        assert_eq!(c[5].fx[0], Fx::new(b'A', 4));
        assert_eq!(c[7].inst, 4);
        assert_eq!(c[7].fx[0], Fx::new(b'E', 0x91));
    }
}
