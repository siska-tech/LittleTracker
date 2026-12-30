//! Basic import of 4-channel ProTracker-style modules ("M.K.", "M!K!",
//! "4CHN", "FLT4") into an editable [`Song`].
//!
//! This is a convenience importer, not a compatible MOD player:
//! * periods are mapped to the nearest note (finetune 0 table),
//! * pitch slide / vibrato depths are converted approximately (Amiga
//!   period units are not linear in pitch; LittleTracker slides are),
//! * Amiga hard panning, the LED filter (E0x), glissando (E3x), vibrato /
//!   tremolo waveform (E4x/E7x), set finetune (E5x), E8x and invert loop
//!   (EFx) are dropped and counted in [`Report::dropped_effects`],
//! * samples that do not fit the sample bank are truncated
//!   ([`Report::truncated_samples`]),
//! * identical channel patterns are shared to fit the pattern pool.
//!
//! Every input is bounds checked: arbitrary bytes produce `Err`, never a
//! panic.
use super::bytes::{FormatError, Reader, Result};
use crate::instrument::{Adsr, Instrument, Kind, LoopMode, SampleInfo, FLAG_INTERPOLATE};
use crate::song::{Cell, Fx, Info, Song, MAX_ORDERS, MAX_PATTERNS, NO_PATTERN, POOL_CELLS};

/// What the importer could not carry over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub patterns: u8,
    pub samples: u8,
    pub dropped_effects: u32,
    pub approximated_effects: u32,
    pub truncated_samples: u8,
    /// Notes outside the range the period table covers.
    pub unmapped_notes: u32,
}

/// Amiga period table, finetune 0, octaves 1..3 (C-1 = 856).
const PERIODS: [u16; 36] = [
    856, 808, 762, 720, 678, 640, 604, 570, 538, 508, 480, 453, //
    428, 404, 381, 360, 340, 320, 302, 285, 269, 254, 240, 226, //
    214, 202, 190, 180, 170, 160, 151, 143, 135, 127, 120, 113,
];

/// Note number given to the first table entry. Period 428 ("C-2" in
/// ProTracker) becomes C-4, the root of every imported sample.
const FIRST_NOTE: u8 = 37;
/// Playback rate of a sample at its root note (period 428, PAL clock).
const ROOT_RATE: u32 = 8287;
const ROOT_NOTE: u8 = 49;

fn note_of(period: u16, report: &mut Report) -> u8 {
    if period == 0 {
        return 0;
    }
    let mut best = 0;
    let mut dist = u16::MAX;
    for (i, &p) in PERIODS.iter().enumerate() {
        let d = p.abs_diff(period);
        if d < dist {
            dist = d;
            best = i;
        }
    }
    // Periods well outside the table still map to its ends.
    if period > PERIODS[0] + PERIODS[0] / 16 || period < PERIODS[35] - PERIODS[35] / 16 {
        report.unmapped_notes += 1;
    }
    FIRST_NOTE + best as u8
}

fn scale(v: u8, num: u16, den: u16) -> u8 {
    (((v as u16 * num) + den / 2) / den).min(255) as u8
}

fn convert_fx(cmd: u8, param: u8, report: &mut Report) -> Fx {
    let x = param >> 4;
    let y = param & 15;
    let fx = |c: u8, p: u8| Fx::new(c, p);
    match cmd {
        0x0 if param == 0 => Fx::NONE,
        0x0 => fx(b'0', param),
        0x1 | 0x2 | 0x3 => {
            report.approximated_effects += 1;
            fx(b'0' + cmd, scale(param, 2, 3).max(if param != 0 { 1 } else { 0 }))
        }
        0x4 => {
            report.approximated_effects += 1;
            fx(b'4', (x << 4) | scale(y, 5, 8).min(15))
        }
        0x5 | 0x6 => fx(b'0' + cmd, param),
        0x7 => fx(b'7', param),
        0x8 => fx(b'8', param),
        0x9 => fx(b'9', param),
        0xA => fx(b'A', param),
        0xB => fx(b'B', param),
        0xC => fx(b'C', param.min(64)),
        // ProTracker rows are decimal digits; LittleTracker Dxx is hex.
        0xD => fx(b'D', (x.min(9) * 10 + y.min(9)).min(127)),
        0xE => match x {
            0x1 | 0x2 => {
                report.approximated_effects += 1;
                fx(b'E', (x << 4) | (y * 3).min(15))
            }
            0x6 | 0x9 | 0xA | 0xB | 0xC | 0xD => fx(b'E', param),
            _ => {
                report.dropped_effects += 1;
                Fx::NONE
            }
        },
        0xF => fx(b'F', param),
        _ => Fx::NONE,
    }
}

/// Channel count implied by the signature at offset 1080, or `None`.
fn channels_for(sig: &[u8]) -> Option<usize> {
    match sig {
        b"M.K." | b"M!K!" | b"4CHN" | b"FLT4" => Some(4),
        _ => None,
    }
}

/// Import `data` into `song` (cleared first). On error `song` holds a
/// partial import and should be cleared by the caller.
pub fn import(data: &[u8], song: &mut Song) -> Result<Report> {
    if data.len() < 1084 {
        return Err(FormatError::Truncated);
    }
    let channels = channels_for(&data[1080..1084]).ok_or(FormatError::BadMagic)?;
    song.clear();
    let mut report = Report::default();
    let mut r = Reader::new(data);
    let title = r.bytes(20)?;
    let mut text = [0u8; 20];
    for (d, &s) in text.iter_mut().zip(title) {
        *d = if (0x20..0x7f).contains(&s) { s } else if s == 0 { 0 } else { b'?' };
    }
    let end = text.iter().position(|&b| b == 0).unwrap_or(20);
    Song::set_text(&mut song.title, core::str::from_utf8(&text[..end]).unwrap_or(""));

    struct Hdr {
        len: usize,
        finetune: i8,
        volume: u8,
        loop_start: usize,
        loop_len: usize,
    }
    let mut hdrs = [const { Hdr { len: 0, finetune: 0, volume: 0, loop_start: 0, loop_len: 0 } }; 31];
    for (i, h) in hdrs.iter_mut().enumerate() {
        let name = r.bytes(22)?;
        h.len = r.u16_be()? as usize * 2;
        let ft = r.u8()? & 15;
        h.finetune = if ft >= 8 { ft as i8 - 16 } else { ft as i8 };
        h.volume = r.u8()?.min(64);
        h.loop_start = r.u16_be()? as usize * 2;
        h.loop_len = r.u16_be()? as usize * 2;
        let inst = &mut song.instruments[i];
        *inst = Instrument::EMPTY;
        let mut nm = [0u8; 16];
        let mut n = 0;
        for &b in name.iter().take(16) {
            if b == 0 {
                break;
            }
            nm[n] = b;
            n += 1;
        }
        inst.set_name(core::str::from_utf8(&nm[..n]).unwrap_or("?"));
        if let Ok(s) = core::str::from_utf8(&nm[..n]) {
            song.samples[i].name = inst.name;
            let _ = s;
        }
    }
    let song_len = r.u8()? as usize;
    let _restart = r.u8()?;
    let order_bytes = r.bytes(128)?;
    let _sig = r.bytes(4)?;
    if song_len == 0 || song_len > 128 {
        return Err(FormatError::Value);
    }
    let patterns = order_bytes.iter().map(|&p| p as usize).max().unwrap_or(0) + 1;
    if patterns > 64 {
        return Err(FormatError::Value);
    }
    let pattern_bytes = patterns * 64 * channels * 4;
    let pdata = r.bytes(pattern_bytes)?;

    song.info = Info {
        channels: channels as u8,
        rows: 64,
        speed: 6,
        bpm: 125,
        order_len: song_len.min(MAX_ORDERS) as u8,
        loop_order: 0,
        volume: 64,
    };

    // Convert each channel of each pattern, sharing identical columns.
    let mut column_id = [[NO_PATTERN; 4]; 64];
    let mut next_id: usize = 0;
    let mut col = [Cell::EMPTY; 64];
    for p in 0..patterns {
        for c in 0..channels {
            let mut used = false;
            for (row, cell) in col.iter_mut().enumerate() {
                let o = ((p * 64 + row) * channels + c) * 4;
                let b = &pdata[o..o + 4];
                let sample = (b[0] & 0xf0) | (b[2] >> 4);
                let period = (((b[0] & 15) as u16) << 8) | b[1] as u16;
                let cmd = b[2] & 15;
                let param = b[3];
                *cell = Cell::EMPTY;
                cell.note = note_of(period, &mut report);
                if sample != 0 && sample <= 31 {
                    cell.inst = sample;
                }
                cell.fx[0] = convert_fx(cmd, param, &mut report);
                used |= !cell.is_empty();
            }
            if !used {
                continue;
            }
            // Reuse an identical column when one exists.
            let mut found = None;
            for id in 0..next_id {
                if song.pattern_cells(id as u8) == Some(&col[..]) {
                    found = Some(id as u8);
                    break;
                }
            }
            let id = match found {
                Some(id) => id,
                None => {
                    if next_id >= MAX_PATTERNS || (next_id + 1) * 64 > POOL_CELLS {
                        return Err(FormatError::Capacity);
                    }
                    let dst = song.pattern_mut(next_id as u8).map_err(|_| FormatError::Capacity)?;
                    dst.copy_from_slice(&col);
                    next_id += 1;
                    (next_id - 1) as u8
                }
            };
            column_id[p][c] = id;
        }
    }
    report.patterns = next_id as u8;
    for (pos, &p) in order_bytes.iter().take(song.info.order_len as usize).enumerate() {
        for c in 0..channels {
            song.orders[pos][c] = column_id[p as usize][c];
        }
    }

    // Sample data follows the patterns, 8-bit signed.
    for (i, h) in hdrs.iter().enumerate() {
        if h.len == 0 {
            continue;
        }
        let avail = r.remaining().min(h.len);
        let raw = r.bytes(avail)?;
        let room = (crate::song::SAMPLE_BANK - ((song.bank_used as usize + 1) & !1)).min(raw.len());
        if room < raw.len() || avail < h.len {
            report.truncated_samples += 1;
        }
        if room == 0 {
            continue;
        }
        let frames = room as u32;
        let mut info = SampleInfo::EMPTY;
        info.name = song.instruments[i].name;
        info.frames = frames;
        info.rate = ROOT_RATE;
        info.root = ROOT_NOTE;
        info.finetune = h.finetune * 8;
        info.volume = h.volume;
        if h.loop_len > 2 && h.loop_start < frames as usize {
            info.loop_start = h.loop_start as u32;
            info.loop_end = ((h.loop_start + h.loop_len) as u32).min(frames);
            info.loop_mode = if info.loop_end > info.loop_start + 1 { LoopMode::Forward } else { LoopMode::Off };
        }
        if song.add_sample(i, info, &raw[..room]).is_err() {
            report.truncated_samples += 1;
            continue;
        }
        report.samples += 1;
        let inst = &mut song.instruments[i];
        inst.kind = Kind::Sample;
        inst.sample = i as u8;
        inst.volume = h.volume;
        inst.adsr = Adsr::new(0, 0, 127, 2);
        inst.flags |= FLAG_INTERPOLATE;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::boxed::Box;
    use std::vec::Vec;

    /// A tiny synthetic module (not taken from any existing file).
    pub(crate) fn tiny_mod() -> Vec<u8> {
        let mut m = std::vec![0u8; 1084];
        m[..8].copy_from_slice(b"testmod\0");
        // Sample 1: 64 bytes, volume 48, loop whole.
        let s = 20;
        m[s..s + 6].copy_from_slice(b"square");
        m[s + 22..s + 24].copy_from_slice(&32u16.to_be_bytes());
        m[s + 25] = 48;
        m[s + 26..s + 28].copy_from_slice(&0u16.to_be_bytes());
        m[s + 28..s + 30].copy_from_slice(&32u16.to_be_bytes());
        m[950] = 2;
        m[952] = 0;
        m[953] = 0;
        m[1080..1084].copy_from_slice(b"M.K.");
        let mut pat = std::vec![0u8; 64 * 4 * 4];
        // Row 0 ch 0: C-2 (428), sample 1, C30.
        pat[0] = 0x01;
        pat[1] = 0xAC;
        pat[2] = 0x1C;
        pat[3] = 0x30;
        // Row 1 ch 1: period 214, sample 1, D10 (decimal 10).
        let o = (1 * 4 + 1) * 4;
        pat[o] = 0x00;
        pat[o + 1] = 214;
        pat[o + 2] = 0x1D;
        pat[o + 3] = 0x10;
        m.extend_from_slice(&pat);
        for i in 0..64 {
            m.push(if i < 32 { 100 } else { 156 });
        }
        m
    }

    #[test]
    fn imports_tiny_module() {
        let mut song = Box::new(Song::new());
        let data = tiny_mod();
        let rep = import(&data, &mut song).unwrap();
        assert_eq!(rep.samples, 1);
        assert_eq!(song.title(), "testmod");
        assert_eq!(song.info.channels, 4);
        assert_eq!(song.info.order_len, 2);
        let p0 = song.orders[0][0];
        let c = song.pattern_cells(p0).unwrap()[0];
        assert_eq!(c.note, ROOT_NOTE);
        assert_eq!(c.inst, 1);
        assert_eq!(c.fx[0], Fx::new(b'C', 0x30));
        let p1 = song.orders[0][1];
        let c = song.pattern_cells(p1).unwrap()[1];
        assert_eq!(c.note, ROOT_NOTE + 12);
        assert_eq!(c.fx[0], Fx::new(b'D', 10));
        // Empty channels take no pool space.
        assert_eq!(song.orders[0][2], NO_PATTERN);
        assert_eq!(song.instruments[0].kind, Kind::Sample);
        assert_eq!(song.samples[0].frames, 64);
        assert_eq!(song.samples[0].loop_mode, LoopMode::Forward);
    }

    #[test]
    fn rejects_garbage_without_panicking() {
        let mut song = Box::new(Song::new());
        let base = tiny_mod();
        let mut seed = 0x1234_5678u32;
        for case in 0..2000 {
            let mut d = base.clone();
            let flips = 1 + case % 16;
            for _ in 0..flips {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let i = seed as usize % d.len();
                d[i] = (seed >> 8) as u8;
            }
            d.truncate(seed as usize % (d.len() + 1));
            let _ = import(&d, &mut song);
        }
        assert!(import(&[0u8; 10], &mut song).is_err());
    }
}
