//! Building blocks shared by the demo songs: rhythm strings expanded over
//! chord progressions. Everything is deterministic (no randomness without
//! a fixed seed) so `lttool demo` always produces identical files.
use crate::dsl::{n, nv, with_fx, Chord};
use littletracker_engine::song::{Cell, NOTE_OFF};

/// Rows per bar in every demo song (4 rows per beat, 4/4).
pub const BAR: usize = 16;

/// Bass/accompaniment rhythm over chords, one char per row:
/// `R` root, `O` root +12, `5` fifth, `3` third, `7` seventh/4th tone,
/// `-` fifth below the root, `.` nothing, `=` note off, upper case of
/// `r`/`o` = accented. Each chord lasts `span` rows; the rhythm repeats.
pub fn bass(chords: &[Chord], span: usize, rhythm: &str, inst: u8, vol: u8) -> Vec<Cell> {
    let r: Vec<u8> = rhythm.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'|').collect();
    let mut out = vec![Cell::EMPTY; chords.len() * span];
    for (i, c) in out.iter_mut().enumerate() {
        let ch = &chords[i / span];
        let k = r[i % r.len()];
        let root = ch.root as i32;
        let note = match k {
            b'R' | b'r' => root,
            b'O' | b'o' => root + 12,
            b'5' => root + ch.tones[2] as i32,
            b'3' => root + ch.tones[1] as i32,
            b'7' => root + if ch.len > 3 { ch.tones[3] as i32 } else { 12 },
            b'-' => root - 5,
            b'=' => {
                c.note = NOTE_OFF;
                continue;
            }
            _ => continue,
        };
        let v = if k.is_ascii_lowercase() { vol * 3 / 4 } else { vol };
        *c = nv(note.clamp(1, 108) as u8, inst, v);
    }
    out
}

/// Drum line: `k` kick, `s` snare, `S` accented snare, `t`/`T` low/high
/// tom, `x` crash-like noise, `.` rest. `drums` = (kick, snare, tom, noise).
pub fn drums(rhythm: &str, rows: usize, drums: (u8, u8, u8, u8)) -> Vec<Cell> {
    let r: Vec<u8> = rhythm.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'|').collect();
    (0..rows)
        .map(|i| match r[i % r.len()] {
            b'k' => nv(25, drums.0, 64),
            b's' => nv(39, drums.1, 52),
            b'S' => nv(39, drums.1, 64),
            b'g' => nv(39, drums.1, 22),
            b't' => nv(32, drums.2, 60),
            b'T' => nv(39, drums.2, 56),
            b'x' => nv(61, drums.3, 40),
            _ => Cell::EMPTY,
        })
        .collect()
}

/// Hi-hat line: `h` closed, `H` accented, `o` open (longer note), `.` rest.
pub fn hats(rhythm: &str, rows: usize, inst: u8, vol: u8) -> Vec<Cell> {
    let r: Vec<u8> = rhythm.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'|').collect();
    (0..rows)
        .map(|i| match r[i % r.len()] {
            b'h' => nv(61, inst, vol * 2 / 3),
            b'H' => nv(61, inst, vol),
            // Open hat: the same noise with the cut delayed (ECx not used).
            b'o' => with_fx(nv(58, inst, vol), b'E', 0xC5),
            _ => Cell::EMPTY,
        })
        .collect()
}

/// Broken-chord line: each `a` plays the next chord tone going up over
/// `range` tones and back; `.` rests; `=` off.
pub fn arp(chords: &[Chord], span: usize, rhythm: &str, inst: u8, vol: u8, range: usize) -> Vec<Cell> {
    let r: Vec<u8> = rhythm.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'|').collect();
    let mut out = vec![Cell::EMPTY; chords.len() * span];
    let mut step = 0usize;
    let cycle = (range * 2).saturating_sub(2).max(1);
    for (i, c) in out.iter_mut().enumerate() {
        if i % span == 0 {
            step = 0;
        }
        match r[i % r.len()] {
            b'a' | b'A' => {
                let k = step % cycle;
                let idx = if k < range { k } else { cycle - k };
                let v = if r[i % r.len()] == b'A' { vol } else { vol * 4 / 5 };
                *c = nv(chords[i / span].tone(idx), inst, v);
                step += 1;
            }
            b'=' => c.note = NOTE_OFF,
            _ => {}
        }
    }
    out
}

/// Chip-style chord stabs: the root with a 0xy arpeggio of the chord.
pub fn stabs(chords: &[Chord], span: usize, rhythm: &str, inst: u8, vol: u8) -> Vec<Cell> {
    let r: Vec<u8> = rhythm.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'|').collect();
    let mut out = vec![Cell::EMPTY; chords.len() * span];
    for (i, c) in out.iter_mut().enumerate() {
        let ch = &chords[i / span];
        match r[i % r.len()] {
            b'x' => *c = with_fx(nv(ch.root, inst, vol), b'0', ch.arp_param()),
            b'X' => *c = with_fx(nv(ch.root, inst, (vol + 12).min(64)), b'0', ch.arp_param()),
            b'=' => c.note = NOTE_OFF,
            _ => {}
        }
    }
    out
}

/// Held chord tone `tone` (0 = root, 1 = third ...) for each chord.
pub fn hold(chords: &[Chord], span: usize, tone: usize, inst: u8, vol: u8) -> Vec<Cell> {
    let mut out = vec![Cell::EMPTY; chords.len() * span];
    for (k, ch) in chords.iter().enumerate() {
        out[k * span] = nv(ch.tone(tone), inst, vol);
    }
    out
}

/// A copy of `src` delayed by `delay` rows at volume `vol` (an echo).
pub fn echo(src: &[Cell], delay: usize, vol: u8) -> Vec<Cell> {
    let mut out = vec![Cell::EMPTY; src.len()];
    for (i, c) in src.iter().enumerate() {
        if i + delay >= src.len() {
            break;
        }
        let mut e = *c;
        if e.note != 0 && e.note < NOTE_OFF {
            e.vol = vol + 1;
        }
        // Keep notes, offs and pitch effects; drop timing/global effects.
        for f in &mut e.fx {
            if matches!(f.cmd, b'B' | b'D' | b'F' | b'G' | b'8') {
                *f = littletracker_engine::Fx::NONE;
            }
        }
        out[i + delay] = e;
    }
    out
}

/// Put `cmd`/`param` on row 0 (e.g. pan 8xx) without disturbing a note.
pub fn tag(mut cells: Vec<Cell>, cmd: u8, param: u8) -> Vec<Cell> {
    if let Some(c) = cells.first_mut() {
        if c.fx.iter().all(|f| f.cmd != cmd) && (c.fx[0].is_none() || c.fx[1].is_none()) {
            *c = with_fx(*c, cmd, param);
        }
    }
    cells
}

/// Overlay: cells of `b` replace empty cells of `a`.
pub fn merge(mut a: Vec<Cell>, b: &[Cell]) -> Vec<Cell> {
    for (x, y) in a.iter_mut().zip(b) {
        if x.is_empty() {
            *x = *y;
        }
    }
    a
}

/// Replace rows `from..` with `b` (e.g. a fill in the last bar).
pub fn splice(mut a: Vec<Cell>, from: usize, b: &[Cell]) -> Vec<Cell> {
    for (i, y) in b.iter().enumerate() {
        if from + i < a.len() {
            a[from + i] = *y;
        }
    }
    a
}

/// Scale volumes (fade-in/out across a column).
pub fn ramp(mut a: Vec<Cell>, from: u8, to: u8) -> Vec<Cell> {
    let len = a.len().max(1);
    for (i, c) in a.iter_mut().enumerate() {
        if c.note != 0 && c.note < NOTE_OFF {
            let base = if c.vol == 0 { 64 } else { c.vol as usize - 1 };
            let gain = if to >= from { from as usize + (to - from) as usize * i / len } else { from as usize - (from - to) as usize * i / len };
            c.vol = (base * gain / 64).min(64) as u8 + 1;
        }
    }
    a
}

/// One note of `inst` held for the whole column (drones, risers).
pub fn single(note: u8, inst: u8, rows: usize) -> Vec<Cell> {
    let mut v = vec![Cell::EMPTY; rows];
    v[0] = n(note, inst);
    v
}

/// Append one order position from per-channel columns.
pub fn section(w: &mut crate::dsl::Writer, cols: &[Vec<Cell>]) {
    let ids: Vec<u8> = cols.iter().map(|c| w.column(c)).collect();
    w.order(&ids);
}

/// Transpose notes by `semis` and set their volume (octave doubling).
pub fn transpose(src: &[Cell], semis: i32, inst: u8, vol: u8) -> Vec<Cell> {
    src.iter()
        .map(|c| {
            let mut e = *c;
            if e.note != 0 && e.note < NOTE_OFF {
                e.note = (e.note as i32 + semis).clamp(1, 108) as u8;
                e.inst = inst + 1;
                e.vol = vol + 1;
            }
            e
        })
        .collect()
}

/// Move every note `steps` scale degrees (negative = down) inside the
/// scale given by its pitch classes (harmony lines).
pub fn diatonic(src: &[Cell], steps: i32, scale: &[i32], inst: u8, vol: u8) -> Vec<Cell> {
    src.iter()
        .map(|c| {
            let mut e = *c;
            if e.note != 0 && e.note < NOTE_OFF {
                let n = e.note as i32 - 1;
                let (oct, pc) = (n.div_euclid(12), n.rem_euclid(12));
                // Nearest scale degree at or below the pitch class.
                let deg = scale.iter().rposition(|&s| s <= pc).unwrap_or(0) as i32;
                let len = scale.len() as i32;
                let t = deg + steps;
                let note = (oct + t.div_euclid(len)) * 12 + scale[t.rem_euclid(len) as usize];
                e.note = (note + 1).clamp(1, 108) as u8;
                e.inst = inst + 1;
                e.vol = vol + 1;
                // Portamento makes no sense on the copy.
                for f in &mut e.fx {
                    if f.cmd == b'3' {
                        *f = littletracker_engine::Fx::NONE;
                    }
                }
            }
            e
        })
        .collect()
}

/// Chords moved by `semis` (bass and drip registers).
pub fn shift(ch: &[crate::dsl::Chord], semis: i32) -> Vec<crate::dsl::Chord> {
    ch.iter()
        .map(|c| {
            let mut c = *c;
            c.root = (c.root as i32 + semis).clamp(1, 108) as u8;
            c
        })
        .collect()
}
