//! Original instrument presets and wavetables (no third-party data).
//!
//! Envelope indices (tables::ENV_MS): 1 = 1 ms, 20 = 4.5 ms, 30 = 10 ms,
//! 40 = 21 ms, 50 = 47 ms, 60 = 103 ms, 70 = 226 ms, 80 = 495 ms,
//! 90 = 1.1 s, 100 = 2.4 s, 110 = 5.2 s, 120 = 11 s.
use crate::instrument::{Adsr, FLAG_INTERPOLATE, Fm, Instrument, Kind, Lfo, Macro, MacroKind, Waveform};
use crate::song::{MAX_WAVES, Song};
use crate::tables;

/// Built-in wavetables written by [`install_waves`].
pub mod wave {
    pub const SOFT: u8 = 0;
    pub const ORGAN: u8 = 1;
    pub const BRIGHT: u8 = 2;
    pub const HOLLOW: u8 = 3;
    pub const VOCAL: u8 = 4;
    pub const STEP: u8 = 5;
    pub const COUNT: usize = 6;
}

fn additive(harmonics: &[(u32, i32)], len: usize, out: &mut [i8]) {
    let mut acc = [0i32; 256];
    for (i, a) in acc.iter_mut().enumerate().take(len) {
        for &(h, amp) in harmonics {
            let phase = ((i as u64 * h as u64 * (1u64 << 32)) / len as u64) as u32;
            *a += tables::sine(phase) * amp;
        }
    }
    let peak = acc[..len].iter().map(|v| v.abs()).max().unwrap_or(1).max(1);
    for (o, a) in out.iter_mut().zip(acc.iter()).take(len) {
        *o = ((*a as i64 * 127) / peak as i64) as i8;
    }
}

/// The preset wavetables, `index` < [`wave::COUNT`].
pub fn preset_wave(index: u8, out: &mut [i8; 64]) {
    match index {
        wave::SOFT => additive(&[(1, 100), (2, 18), (3, 6)], 64, out),
        wave::ORGAN => additive(&[(1, 100), (2, 70), (3, 45), (4, 30), (6, 18), (8, 12)], 64, out),
        wave::BRIGHT => additive(&[(1, 100), (2, 50), (3, 33), (4, 25), (5, 20), (6, 16), (7, 14), (9, 10)], 64, out),
        wave::HOLLOW => additive(&[(1, 100), (3, 45), (5, 25), (7, 14), (9, 8)], 64, out),
        wave::VOCAL => additive(&[(1, 60), (2, 30), (3, 80), (4, 55), (5, 20), (8, 12)], 64, out),
        _ => {
            // 16-level stepped triangle, chip style.
            for (i, o) in out.iter_mut().enumerate() {
                let t = if i < 32 { i } else { 63 - i } as i32;
                *o = ((t / 2) * 17 - 127).clamp(-127, 127) as i8;
            }
        }
    }
}

pub fn install_waves(song: &mut Song) {
    for i in 0..wave::COUNT.min(MAX_WAVES) {
        let mut w = [0i8; 64];
        preset_wave(i as u8, &mut w);
        let _ = song.set_wave(i, &w);
    }
}

pub const NAMES: [&str; 20] = [
    "Lead", "Bass", "Pad", "Bell", "Organ", "Pluck", "Brass", "Kick", "Snare", "Hi-hat", "Noise", "Laser", "Explosion",
    "Retro Piano", "FM E.Piano", "Chip Lead", "FM Bass", "Strings", "Tom", "Coin",
];

pub const COUNT: usize = NAMES.len();

fn psg(name: &str, w: Waveform, duty: u8, adsr: Adsr, vol: u8) -> Instrument {
    let mut i = Instrument::named(name);
    i.kind = Kind::Psg;
    i.wave = w as u8;
    i.duty = duty;
    i.adsr = adsr;
    i.volume = vol;
    i
}

fn fm(name: &str, car: u8, modu: u8, level: u8, feedback: u8, adsr: Adsr, mod_env: Adsr, vol: u8) -> Instrument {
    let mut i = Instrument::named(name);
    i.kind = Kind::Fm;
    i.adsr = adsr;
    i.volume = vol;
    i.fm = Fm { carrier_mult: car, modulator_mult: modu, level, feedback, mod_env, detune: 0 };
    i
}

fn wavetable(name: &str, w: u8, adsr: Adsr, vol: u8) -> Instrument {
    let mut i = Instrument::named(name);
    i.kind = Kind::Wavetable;
    i.wave = w;
    i.adsr = adsr;
    i.volume = vol;
    i.flags = FLAG_INTERPOLATE;
    i
}

/// Preset `index` < [`COUNT`]. Wavetable presets use [`install_waves`].
pub fn preset(index: usize) -> Instrument {
    use Waveform::*;
    let mut i = match index {
        0 => {
            let mut i = psg("Lead", Saw, 128, Adsr::new(8, 70, 100, 50), 44);
            i.vibrato = Lfo { speed: 18, depth: 10, delay: 18 };
            i
        }
        1 => {
            let mut i = psg("Bass", Pulse, 64, Adsr::new(1, 66, 70, 34), 56);
            i.macros[MacroKind::Duty as usize] = Macro::from_values(&[40, 48, 56, 64, 72, 80], 5, 0xff);
            i
        }
        2 => {
            let mut i = wavetable("Pad", wave::SOFT, Adsr::new(84, 90, 100, 88), 40);
            i.vibrato = Lfo { speed: 6, depth: 6, delay: 30 };
            i.tremolo = Lfo { speed: 4, depth: 6, delay: 0 };
            i
        }
        3 => fm("Bell", 2, 7, 70, 0, Adsr::new(1, 104, 0, 96), Adsr::new(1, 90, 20, 80), 46),
        4 => {
            let mut i = wavetable("Organ", wave::ORGAN, Adsr::new(12, 0, 127, 40), 40);
            i.vibrato = Lfo { speed: 26, depth: 4, delay: 0 };
            i
        }
        5 => {
            let mut i = wavetable("Pluck", wave::BRIGHT, Adsr::new(1, 74, 0, 60), 52);
            i.macros[MacroKind::Wave as usize] = Macro::from_values(&[wave::BRIGHT, wave::BRIGHT, wave::SOFT], 2, 0xff);
            i
        }
        6 => {
            let mut i = psg("Brass", Saw, 128, Adsr::new(50, 80, 96, 50), 42);
            i.macros[MacroKind::Pitch as usize] = Macro::from_signed(&[-12, -8, -4, -2, 0], 4, 0xff);
            i.vibrato = Lfo { speed: 20, depth: 8, delay: 24 };
            i
        }
        7 => {
            let mut i = psg("Kick", Sine, 128, Adsr::new(1, 72, 0, 40), 64);
            i.macros[MacroKind::Arpeggio as usize] = Macro::from_signed(&[24, 17, 12, 8, 5, 3, 1, 0], 7, 0xff);
            i
        }
        8 => {
            let mut i = psg("Snare", Noise, 128, Adsr::new(1, 70, 0, 50), 56);
            i.macros[MacroKind::Wave as usize] = Macro::from_values(&[Triangle as u8, Noise as u8], 1, 0xff);
            i.macros[MacroKind::Arpeggio as usize] = Macro::from_signed(&[12, 30, 28], 2, 0xff);
            i
        }
        9 => {
            let mut i = psg("Hi-hat", Noise, 128, Adsr::new(1, 56, 0, 30), 36);
            i.transpose = 36;
            i
        }
        10 => psg("Noise", Noise, 128, Adsr::new(1, 0, 127, 60), 40),
        11 => {
            let mut i = psg("Laser", Pulse, 32, Adsr::new(1, 76, 0, 50), 44);
            i.macros[MacroKind::Arpeggio as usize] =
                Macro::from_signed(&[36, 31, 27, 23, 20, 17, 14, 12, 10, 8, 6, 4, 2, 0], 13, 0xff);
            i.macros[MacroKind::Duty as usize] = Macro::from_values(&[32, 64, 96, 128, 96, 64], 0, 0xff);
            i
        }
        12 => {
            let mut i = psg("Explosion", Noise, 128, Adsr::new(1, 96, 0, 90), 60);
            i.macros[MacroKind::Arpeggio as usize] =
                Macro::from_signed(&[12, 8, 4, 0, -4, -8, -12, -16, -20, -24], 9, 0xff);
            i
        }
        13 => {
            let mut i = psg("Retro Piano", Pulse, 80, Adsr::new(1, 88, 18, 64), 48);
            i.macros[MacroKind::Duty as usize] = Macro::from_values(&[128, 112, 96, 80, 72, 64], 5, 0xff);
            i
        }
        14 => fm("FM E.Piano", 1, 14, 46, 0, Adsr::new(1, 96, 30, 70), Adsr::new(1, 70, 10, 60), 50),
        15 => {
            let mut i = psg("Chip Lead", Pulse, 32, Adsr::new(1, 60, 110, 40), 42);
            i.macros[MacroKind::Duty as usize] = Macro::from_values(&[32, 32, 64, 64], 2, 0xff);
            i.vibrato = Lfo { speed: 24, depth: 8, delay: 20 };
            i
        }
        16 => fm("FM Bass", 1, 1, 64, 5, Adsr::new(1, 80, 60, 36), Adsr::new(1, 62, 24, 40), 58),
        17 => {
            let mut i = wavetable("Strings", wave::BRIGHT, Adsr::new(74, 90, 110, 84), 34);
            i.vibrato = Lfo { speed: 14, depth: 6, delay: 20 };
            i
        }
        18 => {
            let mut i = psg("Tom", Triangle, 128, Adsr::new(1, 78, 0, 50), 60);
            i.macros[MacroKind::Arpeggio as usize] = Macro::from_signed(&[7, 5, 3, 2, 1, 0], 5, 0xff);
            i
        }
        _ => {
            let mut i = psg("Coin", Pulse, 64, Adsr::new(1, 74, 0, 40), 44);
            i.macros[MacroKind::Arpeggio as usize] = Macro::from_signed(&[0, 0, 0, 5, 5, 5, 5, 5, 5, 5], 9, 0xff);
            i
        }
    };
    if i.name == [0; 16] {
        i.set_name(NAMES[index.min(COUNT - 1)]);
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_distinct_and_named() {
        for a in 0..COUNT {
            let p = preset(a);
            assert_eq!(p.name(), NAMES[a]);
            for b in a + 1..COUNT {
                assert_ne!(p, preset(b));
            }
        }
    }

    #[test]
    fn waves_are_normalized() {
        for i in 0..wave::COUNT as u8 {
            let mut w = [0i8; 64];
            preset_wave(i, &mut w);
            let peak = w.iter().map(|v| v.unsigned_abs()).max().unwrap();
            assert!(peak >= 120, "wave {i} peak {peak}");
        }
    }
}
