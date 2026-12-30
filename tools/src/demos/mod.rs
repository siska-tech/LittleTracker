//! The five original demo songs. Each `build` function writes a complete
//! song into an empty [`Song`]; `lttool demo` saves them as LTRK, LTM1 and
//! WAV. All melodies, chord progressions and arrangements were written for
//! LittleTracker and are released under CC0 (see docs/ASSET-LICENSES.md).
pub mod beyond_the_horizon;
pub mod common;
pub mod crystal_cavern;
pub mod iron_colossus;
pub mod midnight_terminal;
pub mod silicon_dawn;

use littletracker_engine::Song;

pub struct Demo {
    pub file: &'static str,
    pub title: &'static str,
    pub mood: &'static str,
    pub build: fn(&mut Song),
}

pub const DEMOS: &[Demo] = &[
    Demo { file: "silicon-dawn", title: "Silicon Dawn", mood: "bright chiptune opener (title screen / stage 1), A minor, 150 BPM", build: silicon_dawn::build },
    Demo { file: "crystal-cavern", title: "Crystal Cavern", mood: "slow glassy exploration theme, D dorian, 90 BPM", build: crystal_cavern::build },
    Demo { file: "iron-colossus", title: "Iron Colossus", mood: "boss battle, E minor with phrygian intro, 165 BPM", build: iron_colossus::build },
    Demo { file: "midnight-terminal", title: "Midnight Terminal", mood: "night-time synthwave, F minor, 100 BPM", build: midnight_terminal::build },
    Demo { file: "beyond-the-horizon", title: "Beyond the Horizon", mood: "ending / credits anthem, G major, 120 BPM, plays once", build: beyond_the_horizon::build },
];
