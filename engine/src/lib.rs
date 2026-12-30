//! LittleTracker engine: a reusable `no_std` music and sound-effect engine.
//!
//! * Synthesis: PSG (pulse with duty, triangle, saw, sine, LFSR noise),
//!   wavetables, 2-operator FM and PCM samples. Integer arithmetic only.
//! * A tracker sequencer with FastTracker II style effects on a linear
//!   pitch scale, timed in output frames (no drift, no dependence on the
//!   caller's frame rate or I/O).
//! * Formats: LTRK (editable), LTM1 (game playback, read in place), MOD
//!   import, WAV writing helpers.
//! * A game API with BGM/SFX voices, priorities, ducking and fades.
//!
//! No allocation, no I/O, no unsafe code, no platform dependency.
#![no_std]
#![forbid(unsafe_code)]

pub mod engine;
pub mod format;
pub mod game;
pub mod instrument;
pub mod player;
#[cfg(feature = "editor")]
pub mod presets;
pub mod seq;
pub mod song;
pub mod tables;
pub mod voice;

pub use engine::{Engine, Meters};
pub use instrument::{Adsr, Fm, Instrument, Kind, Lfo, LoopMode, Macro, MacroKind, SampleInfo, Waveform};
pub use player::Player;
pub use song::{Cell, Fx, Info, SongView};
pub use voice::Quality;

#[cfg(feature = "editor")]
pub use song::Song;

/// Note name ("C-4", "F#2") of a cell note value 1..=108.
pub fn note_name(note: u8) -> [u8; 3] {
    const NAMES: [&[u8; 2]; 12] = [b"C-", b"C#", b"D-", b"D#", b"E-", b"F-", b"F#", b"G-", b"G#", b"A-", b"A#", b"B-"];
    match note {
        song::NOTE_OFF => *b"===",
        song::NOTE_CUT => *b"^^^",
        1..=song::NOTE_MAX => {
            let n = (note - 1) as usize;
            let name = NAMES[n % 12];
            [name[0], name[1], b'0' + (n / 12) as u8]
        }
        _ => *b"---",
    }
}
