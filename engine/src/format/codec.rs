//! Field codecs shared by LTRK and LTM1: packed patterns, instruments and
//! sample headers. Every decoder validates ranges; nothing is trusted.
use super::bytes::{FormatError, Reader, Result, Sink};
use crate::instrument::{Adsr, Fm, Instrument, Kind, Lfo, LoopMode, MACROS, Macro, MACRO_LEN, NAME_LEN, NONE, SampleInfo, Waveform};
use crate::song::{Cell, Fx, MAX_INSTRUMENTS, MAX_ROWS, NOTE_CUT, NOTE_MAX, NOTE_OFF};

pub const END_OF_PATTERN: u8 = 0xff;

pub fn valid_cmd(c: u8) -> bool {
    c == 0 || c.is_ascii_digit() || c.is_ascii_uppercase()
}

pub fn valid_cell(c: &Cell) -> bool {
    (c.note <= NOTE_MAX || c.note == NOTE_OFF || c.note == NOTE_CUT)
        && (c.inst as usize) <= MAX_INSTRUMENTS
        && c.vol <= 65
        && c.fx.iter().all(|f| valid_cmd(f.cmd) && (f.cmd != 0 || f.param == 0))
}

/// Packed rows: `[skip, flags, fields...]*` then 0xff. `skip` counts empty
/// rows before the next stored one; flags bit 0 note, 1 instrument,
/// 2 volume, 3 effect 1, 4 effect 2.
pub fn write_pattern(cells: &[Cell], sink: &mut dyn Sink) {
    let mut next = 0usize;
    for (row, c) in cells.iter().enumerate() {
        if c.is_empty() {
            continue;
        }
        sink.u8((row - next) as u8);
        next = row + 1;
        let flags = (c.note != 0) as u8
            | ((c.inst != 0) as u8) << 1
            | ((c.vol != 0) as u8) << 2
            | ((!c.fx[0].is_none()) as u8) << 3
            | ((!c.fx[1].is_none()) as u8) << 4;
        sink.u8(flags);
        if flags & 1 != 0 {
            sink.u8(c.note);
        }
        if flags & 2 != 0 {
            sink.u8(c.inst);
        }
        if flags & 4 != 0 {
            sink.u8(c.vol);
        }
        for i in 0..2 {
            if flags & (8 << i) != 0 {
                sink.put(&[c.fx[i].cmd, c.fx[i].param]);
            }
        }
    }
    sink.u8(END_OF_PATTERN);
}

/// Decode packed rows; `emit(row, cell)` for each stored row. `rows` is the
/// pattern length.
pub fn read_pattern(r: &mut Reader<'_>, rows: usize, mut emit: impl FnMut(usize, Cell)) -> Result<()> {
    let mut next = 0usize;
    for _ in 0..=MAX_ROWS {
        let skip = r.u8()?;
        if skip == END_OF_PATTERN {
            return Ok(());
        }
        let row = next + skip as usize;
        if row >= rows {
            return Err(FormatError::Bounds);
        }
        let flags = r.u8()?;
        if flags == 0 || flags & !0x1f != 0 {
            return Err(FormatError::Value);
        }
        let mut c = Cell::EMPTY;
        if flags & 1 != 0 {
            c.note = r.u8()?;
        }
        if flags & 2 != 0 {
            c.inst = r.u8()?;
        }
        if flags & 4 != 0 {
            c.vol = r.u8()?;
        }
        for i in 0..2 {
            if flags & (8 << i) != 0 {
                c.fx[i] = Fx { cmd: r.u8()?, param: r.u8()? };
                if c.fx[i].cmd == 0 {
                    return Err(FormatError::Value);
                }
            }
        }
        if !valid_cell(&c) || c.is_empty() {
            return Err(FormatError::Value);
        }
        emit(row, c);
        next = row + 1;
    }
    // More stored rows than a pattern can hold.
    Err(FormatError::Bounds)
}

/// Skip a packed pattern (LTM1 random access), returning how many rows it
/// claims; validates as it goes.
pub fn scan_pattern(r: &mut Reader<'_>, rows: usize) -> Result<()> {
    read_pattern(r, rows, |_, _| {})
}

fn write_adsr(a: &Adsr, s: &mut dyn Sink) {
    s.put(&[a.attack, a.decay, a.sustain, a.release]);
}

fn read_adsr(r: &mut Reader<'_>) -> Result<Adsr> {
    let [attack, decay, sustain, release] = r.array::<4>()?;
    if [attack, decay, sustain, release].iter().any(|&v| v > 127) {
        return Err(FormatError::Value);
    }
    Ok(Adsr { attack, decay, sustain, release })
}

fn write_lfo(l: &Lfo, s: &mut dyn Sink) {
    s.put(&[l.speed, l.depth, l.delay]);
}

fn read_lfo(r: &mut Reader<'_>) -> Result<Lfo> {
    let [speed, depth, delay] = r.array::<3>()?;
    Ok(Lfo { speed, depth, delay })
}

pub fn write_instrument(i: &Instrument, s: &mut dyn Sink) {
    s.put(&i.name);
    s.put(&[i.kind as u8, i.wave, i.duty, i.volume, i.pan]);
    write_adsr(&i.adsr, s);
    s.put(&[i.fm.carrier_mult, i.fm.modulator_mult, i.fm.level, i.fm.feedback]);
    write_adsr(&i.fm.mod_env, s);
    s.put(&[i.fm.detune as u8, i.sample, i.transpose as u8, i.finetune as u8]);
    write_lfo(&i.vibrato, s);
    write_lfo(&i.tremolo, s);
    s.u8(i.flags);
    s.u8(MACROS as u8);
    for m in &i.macros {
        s.put(&[m.len, m.loop_start, m.release]);
        s.put(&m.values[..m.len as usize]);
    }
}

pub fn read_instrument(r: &mut Reader<'_>) -> Result<Instrument> {
    let mut i = Instrument::EMPTY;
    i.name = r.array::<NAME_LEN>()?;
    for b in &mut i.name {
        if *b != 0 && !(0x20..0x7f).contains(b) {
            *b = b'?';
        }
    }
    let [kind, wave, duty, volume, pan] = r.array::<5>()?;
    i.kind = Kind::from_u8(kind).ok_or(FormatError::Value)?;
    if i.kind == Kind::Psg && Waveform::from_u8(wave).is_none() {
        return Err(FormatError::Value);
    }
    if volume > 64 {
        return Err(FormatError::Value);
    }
    (i.wave, i.duty, i.volume, i.pan) = (wave, duty, volume, pan);
    i.adsr = read_adsr(r)?;
    let [car, modu, level, feedback] = r.array::<4>()?;
    if car > 15 || modu > 15 || level > 127 || feedback > 7 {
        return Err(FormatError::Value);
    }
    let mod_env = read_adsr(r)?;
    let [detune, sample, transpose, finetune] = r.array::<4>()?;
    i.fm = Fm { carrier_mult: car, modulator_mult: modu, level, feedback, mod_env, detune: detune as i8 };
    i.sample = sample;
    i.transpose = transpose as i8;
    i.finetune = finetune as i8;
    if !(-96..=96).contains(&i.transpose) {
        return Err(FormatError::Value);
    }
    i.vibrato = read_lfo(r)?;
    i.tremolo = read_lfo(r)?;
    i.flags = r.u8()?;
    let count = r.u8()? as usize;
    if count > MACROS {
        return Err(FormatError::Value);
    }
    for k in 0..count {
        let [len, loop_start, release] = r.array::<3>()?;
        if len as usize > MACRO_LEN
            || (loop_start != NONE && loop_start >= len)
            || (release != NONE && release >= len)
        {
            return Err(FormatError::Value);
        }
        let mut m = Macro::OFF;
        m.values[..len as usize].copy_from_slice(r.bytes(len as usize)?);
        m.len = len;
        m.loop_start = if len == 0 { NONE } else { loop_start };
        m.release = if len == 0 { NONE } else { release };
        i.macros[k] = m;
    }
    Ok(i)
}

pub const SAMPLE_HEADER: usize = 37;

pub fn write_sample_header(s: &SampleInfo, sink: &mut dyn Sink) {
    sink.put(&s.name);
    sink.u32(s.frames);
    sink.u32(s.loop_start);
    sink.u32(s.loop_end);
    sink.put(&[s.loop_mode as u8, s.sixteen as u8]);
    sink.u32(s.rate);
    sink.put(&[s.root, s.finetune as u8, s.volume]);
}

/// Decode and validate a sample header (offset is set by the caller).
pub fn read_sample_header(r: &mut Reader<'_>) -> Result<SampleInfo> {
    let mut s = SampleInfo::EMPTY;
    s.name = r.array::<NAME_LEN>()?;
    s.frames = r.u32()?;
    s.loop_start = r.u32()?;
    s.loop_end = r.u32()?;
    let [mode, sixteen] = r.array::<2>()?;
    s.loop_mode = LoopMode::from_u8(mode).ok_or(FormatError::Value)?;
    s.sixteen = match sixteen {
        0 => false,
        1 => true,
        _ => return Err(FormatError::Value),
    };
    s.rate = r.u32()?;
    let [root, finetune, volume] = r.array::<3>()?;
    (s.root, s.finetune, s.volume) = (root, finetune as i8, volume);
    if s.frames == 0
        || s.frames > 1 << 24
        || !(1000..=96_000).contains(&s.rate)
        || !(1..=NOTE_MAX).contains(&s.root)
        || s.volume > 64
    {
        return Err(FormatError::Value);
    }
    if s.loop_mode != LoopMode::Off && (s.loop_start >= s.loop_end || s.loop_end > s.frames) {
        return Err(FormatError::Value);
    }
    Ok(s)
}
