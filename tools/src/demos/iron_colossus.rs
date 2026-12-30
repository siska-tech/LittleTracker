//! "Iron Colossus" — boss battle in E minor with a phrygian intro, 165 BPM.
//! Brass lead doubled an octave up, galloping FM bass, power-chord stabs.
//! Original composition for LittleTracker (CC0).
use super::common::*;
use crate::dsl::{chords, parse, Writer};
use littletracker_engine::presets::preset;
use littletracker_engine::{Adsr, Info, Song};

const BRASS: u8 = 0;
const DOUBLE: u8 = 1;
const BASS: u8 = 2;
const KICK: u8 = 3;
const SNARE: u8 = 4;
const HAT: u8 = 5;
const STAB: u8 = 6;
const TOM: u8 = 7;
const CRASH: u8 = 8;
const BOOM: u8 = 9;
const DR: (u8, u8, u8, u8) = (KICK, SNARE, TOM, CRASH);

pub fn build(song: &mut Song) {
    let info = Info { channels: 7, rows: 64, speed: 6, bpm: 165, ..Info::DEFAULT };
    let mut w = Writer::new(song, "Iron Colossus", "LittleTracker demo", info);
    w.instrument(BRASS as usize, {
        let mut i = preset(6);
        i.volume = 46;
        i
    });
    w.instrument(DOUBLE as usize, {
        let mut i = preset(15);
        i.set_name("Lead Double");
        i.volume = 26;
        i
    });
    w.instrument(BASS as usize, preset(16));
    w.instrument(KICK as usize, preset(7));
    w.instrument(SNARE as usize, preset(8));
    w.instrument(HAT as usize, {
        let mut i = preset(9);
        i.volume = 30;
        i
    });
    w.instrument(STAB as usize, {
        let mut i = preset(0);
        i.set_name("Power Stab");
        i.adsr = Adsr::new(1, 70, 30, 30);
        i.vibrato.depth = 0;
        i.volume = 32;
        i
    });
    w.instrument(TOM as usize, preset(18));
    w.instrument(CRASH as usize, {
        let mut i = preset(10);
        i.set_name("Crash");
        i.adsr = Adsr::new(1, 92, 0, 70);
        i.volume = 30;
        i
    });
    w.instrument(BOOM as usize, {
        let mut i = preset(12);
        i.volume = 40;
        i
    });

    let rows = w.rows();
    let intro = chords("E5 F5 E5 F5", 3);
    let a = chords("Em C D B", 3);
    let b = chords("Am Em F B", 3);
    let b2 = chords("Am Em C B", 3);
    let fin = chords("C D Em Em", 3);
    let power = |c: &[crate::dsl::Chord]| -> Vec<crate::dsl::Chord> {
        c.iter().map(|c| crate::dsl::Chord { tones: [0, 7, 12, 0], len: 3, ..*c }).collect()
    };

    let m_a1 = "/2 E5 . . . . . G5 . | E5 . . C5 . . E5 . | F#5 . . . . . A5 . | F#5 . . D#5 . . B4 .";
    let m_a2 = "/2 E5 . . . . . G5 . | B5 . . A5 . . G5 . | F#5 . . . D5 . F#5 . | B5 . . . . . = .";
    let m_b1 = "/2 C6 . . B5 . . A5 . | B5 . . . G5 . E5 . | F5 . . . A5 . C6 . | B5 . . . A5 . D#5 .";
    let m_b2 = "/2 A5 . . . C6 . . E6 | D6 . . . B5 . . G5 | C6 . . . E6 . G6 . | F#6 . . . . . . =";
    let m_fin = "/2 G5 . . . . . E5 . | A5 . . . . . F#5 . | E5 . . . . . . . | . . . . . . = .";
    let brass = |t: &str| tag(parse(t, rows, Some(BRASS)), b'8', 0x70);
    let double = |c: &[_]| tag(transpose(c, 12, DOUBLE, 30), b'8', 0x98);

    let gallop = |c: &[_]| bass(&shift(c, -12), BAR, "R.RrR.RrR.RrO.Rr", BASS, 60);
    let beat = "k.k.s.k.k.k.s.kk k.k.s.k.k.k.s.kk k.k.s.k.k.k.s.kk k.k.s.k.s.ssSSSS";
    let hat = "h.H.h.H.h.H.h.H.";
    let stab = |c: &[_]| tag(stabs(&power(c), BAR, "X..x..x...x.x...", STAB, 36), b'8', 0xb0);
    let hit = |mut v: Vec<littletracker_engine::Cell>| {
        v[0] = crate::dsl::nv(37, BOOM, 50);
        v
    };
    let empty = vec![littletracker_engine::Cell::EMPTY; rows];
    let crash = |mut v: Vec<littletracker_engine::Cell>| {
        v[0] = crate::dsl::nv(61, CRASH, 44);
        v
    };

    let (a1, a2, b1, bb2, f1) = (brass(m_a1), brass(m_a2), brass(m_b1), brass(m_b2), brass(m_fin));
    // Intro ostinato on the double voice, low register.
    let ostinato = tag(parse(&"E4 E4 F4 E4 G4 E4 F4 E4 ".repeat(8), rows, Some(DOUBLE)), b'8', 0x98);
    let toms = drums("t...t...t...T.T. t...t...t...TTTT", rows, DR);

    // 0 intro
    section(&mut w, &[empty.clone(), ostinato.clone(), bass(&shift(&intro, -12), BAR, "R...R...R...RRRR", BASS, 56), drums("k...............", rows, DR), empty.clone(), stab(&intro), hit(toms.clone())]);
    // 1-4 main
    let main = |w: &mut Writer, lead: &[littletracker_engine::Cell], ch: &[crate::dsl::Chord], first: bool| {
        let d = drums(beat, rows, DR);
        section(w, &[lead.to_vec(), double(lead), gallop(ch), if first { crash(d) } else { d }, hats(hat, rows, HAT, 34), stab(ch), empty.clone()]);
    };
    main(&mut w, &a1, &a, true);
    main(&mut w, &a2, &a, false);
    main(&mut w, &b1, &b, true);
    main(&mut w, &bb2, &b2, false);
    // 5-6 breakdown, then a build-up with a snare roll
    section(&mut w, &[empty.clone(), ostinato.clone(), bass(&shift(&intro, -12), BAR, "R.......R.......", BASS, 56), crash(drums("k.......s.......", rows, DR)), hats("h...", rows, HAT, 30), stab(&intro), toms.clone()]);
    let roll = drums("k...s...k...s... k...s...k...s... k.s.k.s.k.s.k.s. ssssssssSSSSSSSS", rows, DR);
    section(&mut w, &[empty.clone(), ostinato, bass(&shift(&intro, -12), BAR, "RRRRRRRRRRRRRRRR", BASS, 52), roll, hats("hH", rows, HAT, 32), stab(&intro), hit(empty.clone())]);
    // 7-10 main again
    main(&mut w, &a1, &a, true);
    main(&mut w, &a2, &a, false);
    main(&mut w, &b1, &b, true);
    main(&mut w, &bb2, &b2, false);
    // 11 final phrase, loops to the main theme
    section(&mut w, &[f1.clone(), double(&f1), gallop(&fin), crash(drums(beat, rows, DR)), hats(hat, rows, HAT, 34), stab(&fin), hit(empty)]);
    w.loop_to(1);
}
