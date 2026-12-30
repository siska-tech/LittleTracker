//! Instrument, envelope, macro and sample descriptions. These are plain
//! data: the voice reads them every control block and every tick.

/// Synthesis method of an instrument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Psg = 0,
    Wavetable = 1,
    Fm = 2,
    Sample = 3,
}

impl Kind {
    pub const fn from_u8(v: u8) -> Option<Self> {
        Some(match v {
            0 => Self::Psg,
            1 => Self::Wavetable,
            2 => Self::Fm,
            3 => Self::Sample,
            _ => return None,
        })
    }
}

/// PSG waveform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Waveform {
    Pulse = 0,
    Triangle = 1,
    Saw = 2,
    Sine = 3,
    /// 15-bit LFSR (white-ish noise).
    Noise = 4,
    /// 7-bit LFSR (short, metallic periodic noise).
    NoiseShort = 5,
}

impl Waveform {
    pub const COUNT: u8 = 6;
    pub const fn from_u8(v: u8) -> Option<Self> {
        Some(match v {
            0 => Self::Pulse,
            1 => Self::Triangle,
            2 => Self::Saw,
            3 => Self::Sine,
            4 => Self::Noise,
            5 => Self::NoiseShort,
            _ => return None,
        })
    }
}

/// ADSR. Times are indices into `tables::ENV_MS` (0 = instant, 127 = 20 s);
/// sustain is a linear level 0..=127. Decay and release fall exponentially
/// (linearly in dB); attack rises linearly in amplitude.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adsr {
    pub attack: u8,
    pub decay: u8,
    pub sustain: u8,
    pub release: u8,
}

impl Adsr {
    pub const ORGAN: Self = Self { attack: 0, decay: 0, sustain: 127, release: 20 };
    pub const fn new(attack: u8, decay: u8, sustain: u8, release: u8) -> Self {
        Self { attack, decay, sustain, release }
    }
}

pub const MACRO_LEN: usize = 32;
pub const NONE: u8 = 0xff;

/// Which instrument macro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum MacroKind {
    /// Volume 0..=64, multiplied with the note volume.
    Volume = 0,
    /// Arpeggio: semitone offset (signed) from the note.
    Arpeggio = 1,
    /// Pitch offset in 1/16 semitone (signed), not accumulated.
    Pitch = 2,
    /// Pulse duty 0..=255 (PSG pulse) or FM modulator level 0..=127.
    Duty = 3,
    /// Wavetable index (wavetable instruments) or PSG waveform.
    Wave = 4,
}

pub const MACROS: usize = 5;

/// A tick-rate step sequence (Furnace/LSDJ style "table"). `len == 0` is off.
/// At `release` the macro holds until the note is released. After the last
/// step it jumps to `loop_start`, or holds the last value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Macro {
    pub len: u8,
    pub loop_start: u8,
    pub release: u8,
    pub values: [u8; MACRO_LEN],
}

impl Macro {
    pub const OFF: Self = Self { len: 0, loop_start: NONE, release: NONE, values: [0; MACRO_LEN] };

    pub fn from_values(values: &[u8], loop_start: u8, release: u8) -> Self {
        let mut m = Self::OFF;
        let n = values.len().min(MACRO_LEN);
        m.values[..n].copy_from_slice(&values[..n]);
        m.len = n as u8;
        m.loop_start = if (loop_start as usize) < n { loop_start } else { NONE };
        m.release = if (release as usize) < n { release } else { NONE };
        m
    }

    pub fn from_signed(values: &[i8], loop_start: u8, release: u8) -> Self {
        let mut bytes = [0u8; MACRO_LEN];
        for (b, v) in bytes.iter_mut().zip(values) {
            *b = *v as u8;
        }
        Self::from_values(&bytes[..values.len().min(MACRO_LEN)], loop_start, release)
    }

    pub const fn is_on(&self) -> bool {
        self.len != 0
    }

    /// Next position after `pos`; `released` lets the macro pass `release`.
    pub fn advance(&self, pos: u8, released: bool) -> u8 {
        if self.len == 0 {
            return 0;
        }
        if pos == self.release && !released {
            return pos;
        }
        let next = pos.saturating_add(1);
        if next < self.len {
            return next;
        }
        // A held note that loops back over the release point stops there
        // on the next pass (the first branch above).
        if self.loop_start != NONE { self.loop_start } else { self.len - 1 }
    }
}

/// Low-frequency oscillator applied by the instrument (vibrato or tremolo).
/// `speed`: phase step per tick (1/256 cycle). `depth`: vibrato 1/16
/// semitone, tremolo volume units. `delay`: ticks before it starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lfo {
    pub speed: u8,
    pub depth: u8,
    pub delay: u8,
}

/// 2-operator FM. Multipliers: index 0 = x0.5, n = xn (1..=15).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fm {
    pub carrier_mult: u8,
    pub modulator_mult: u8,
    /// Modulation index 0..=127 (127 = 2 cycles, about 4 pi radians).
    pub level: u8,
    /// Modulator self-feedback 0..=7.
    pub feedback: u8,
    /// Modulator envelope (the carrier uses the instrument ADSR).
    pub mod_env: Adsr,
    /// Fine detune of the modulator in 1/64 semitone (signed).
    pub detune: i8,
}

impl Fm {
    pub const DEFAULT: Self =
        Self { carrier_mult: 1, modulator_mult: 1, level: 32, feedback: 0, mod_env: Adsr::new(0, 60, 64, 40), detune: 0 };
}

pub const NAME_LEN: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Instrument {
    pub name: [u8; NAME_LEN],
    pub kind: Kind,
    /// PSG: [`Waveform`]. Wavetable: wave index.
    pub wave: u8,
    /// Pulse duty 0..=255 (128 = 50 %).
    pub duty: u8,
    /// 0..=64.
    pub volume: u8,
    /// 0 = left, 128 = centre, 255 = right.
    pub pan: u8,
    pub adsr: Adsr,
    pub fm: Fm,
    /// Sample index (sample instruments).
    pub sample: u8,
    /// Semitones added to every note.
    pub transpose: i8,
    /// 1/64 semitone.
    pub finetune: i8,
    pub vibrato: Lfo,
    pub tremolo: Lfo,
    pub macros: [Macro; MACROS],
    /// Bit 0: linear interpolation (wavetable and sample).
    pub flags: u8,
}

pub const FLAG_INTERPOLATE: u8 = 1;

impl Instrument {
    pub const EMPTY: Self = Self {
        name: [0; NAME_LEN],
        kind: Kind::Psg,
        wave: Waveform::Pulse as u8,
        duty: 128,
        volume: 48,
        pan: 128,
        adsr: Adsr::new(0, 40, 90, 24),
        fm: Fm::DEFAULT,
        sample: 0,
        transpose: 0,
        finetune: 0,
        vibrato: Lfo { speed: 0, depth: 0, delay: 0 },
        tremolo: Lfo { speed: 0, depth: 0, delay: 0 },
        macros: [Macro::OFF; MACROS],
        flags: 0,
    };

    pub fn named(name: &str) -> Self {
        let mut i = Self::EMPTY;
        i.set_name(name);
        i
    }

    pub fn set_name(&mut self, name: &str) {
        self.name = [0; NAME_LEN];
        let mut n = 0;
        for &b in name.as_bytes() {
            if n == NAME_LEN {
                break;
            }
            self.name[n] = if (0x20..0x7f).contains(&b) { b } else { b'?' };
            n += 1;
        }
    }

    pub fn name(&self) -> &str {
        let end = self.name.iter().position(|&b| b == 0).unwrap_or(NAME_LEN);
        core::str::from_utf8(&self.name[..end]).unwrap_or("")
    }

    pub fn macro_of(&self, kind: MacroKind) -> &Macro {
        &self.macros[kind as usize]
    }

    pub fn macro_mut(&mut self, kind: MacroKind) -> &mut Macro {
        &mut self.macros[kind as usize]
    }
}

/// Loop mode of a sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum LoopMode {
    Off = 0,
    Forward = 1,
    PingPong = 2,
}

impl LoopMode {
    pub const fn from_u8(v: u8) -> Option<Self> {
        Some(match v {
            0 => Self::Off,
            1 => Self::Forward,
            2 => Self::PingPong,
            _ => return None,
        })
    }
}

/// Description of one sample in a sample bank. Frames are mono.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SampleInfo {
    pub name: [u8; NAME_LEN],
    /// Byte offset in the bank.
    pub offset: u32,
    /// Length in frames.
    pub frames: u32,
    pub loop_start: u32,
    pub loop_end: u32,
    pub loop_mode: LoopMode,
    /// `true`: signed 16-bit little endian. `false`: signed 8-bit.
    pub sixteen: bool,
    /// Sample rate at the root note.
    pub rate: u32,
    /// Root note (1 = C-0 .. 108 = B-8, same numbering as cells).
    pub root: u8,
    /// 1/64 semitone.
    pub finetune: i8,
    /// 0..=64.
    pub volume: u8,
}

impl SampleInfo {
    pub const EMPTY: Self = Self {
        name: [0; NAME_LEN],
        offset: 0,
        frames: 0,
        loop_start: 0,
        loop_end: 0,
        loop_mode: LoopMode::Off,
        sixteen: false,
        rate: 16_000,
        root: 49,
        finetune: 0,
        volume: 64,
    };

    pub const fn bytes(&self) -> u32 {
        if self.sixteen { self.frames * 2 } else { self.frames }
    }

    /// True when the loop points describe a usable loop.
    pub const fn loops(&self) -> bool {
        !matches!(self.loop_mode, LoopMode::Off) && self.loop_start < self.loop_end && self.loop_end <= self.frames
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macro_loop_and_release() {
        let m = Macro::from_values(&[1, 2, 3, 4], 1, NONE);
        let mut pos = 0;
        let mut seen = [0u8; 8];
        for s in &mut seen {
            *s = m.values[pos as usize];
            pos = m.advance(pos, false);
        }
        assert_eq!(seen, [1, 2, 3, 4, 2, 3, 4, 2]);
        // Held at release until released.
        let m = Macro::from_values(&[9, 8, 7, 6], NONE, 1);
        assert_eq!(m.advance(0, false), 1);
        assert_eq!(m.advance(1, false), 1);
        assert_eq!(m.advance(1, true), 2);
        assert_eq!(m.advance(3, true), 3);
    }
}
