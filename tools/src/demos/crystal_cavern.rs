//! "Crystal Cavern" — slow, glassy exploration theme in D dorian, 90 BPM.
//! FM bells with a delayed echo voice, wavetable pads, dripping plucks.
//! Original composition for LittleTracker (CC0).
use super::common::*;
use crate::dsl::{chords, parse, Writer};
use littletracker_engine::presets::preset;
use littletracker_engine::{Adsr, Info, Song, Waveform};

const BELL: u8 = 0;
const PAD: u8 = 1;
const BASS: u8 = 2;
const DRIP: u8 = 3;
const SHAKER: u8 = 4;
const KICK: u8 = 5;
const SNARE: u8 = 6;
const ECHO: u8 = 7;
const DR: (u8, u8, u8, u8) = (KICK, SNARE, KICK, SHAKER);

pub fn build(song: &mut Song) {
    let info = Info { channels: 8, rows: 64, speed: 6, bpm: 90, ..Info::DEFAULT };
    let mut w = Writer::new(song, "Crystal Cavern", "LittleTracker demo", info);
    w.instrument(BELL as usize, preset(3));
    w.instrument(PAD as usize, {
        let mut i = preset(2);
        i.volume = 30;
        i
    });
    w.instrument(BASS as usize, {
        let mut i = preset(1);
        i.set_name("Cave Bass");
        i.wave = Waveform::Triangle as u8;
        i.macros = [littletracker_engine::Macro::OFF; 5];
        i.adsr = Adsr::new(6, 84, 96, 50);
        i.volume = 60;
        i
    });
    w.instrument(DRIP as usize, {
        let mut i = preset(5);
        i.set_name("Drip");
        i.volume = 30;
        i.adsr = Adsr::new(1, 66, 0, 56);
        i
    });
    w.instrument(SHAKER as usize, {
        let mut i = preset(9);
        i.set_name("Shaker");
        i.volume = 18;
        i
    });
    w.instrument(KICK as usize, {
        let mut i = preset(7);
        i.volume = 46;
        i
    });
    w.instrument(SNARE as usize, {
        let mut i = preset(8);
        i.volume = 30;
        i
    });
    w.instrument(ECHO as usize, {
        let mut i = preset(3);
        i.set_name("Bell Echo");
        i.volume = 26;
        i
    });

    let rows = w.rows();
    let a = chords("Dm7 Em7 Dm7 Cmaj7", 4);
    let b = chords("Bbmaj7 C Dm7 Am7", 4);
    let c = chords("Gm7 Am7 Bbmaj7 A", 4);

    let m_a1 = "/2 D6 . . A5 . . C6 . | B5 . . G5 . . E5 . | F5 . A5 . D6 . E6 . | C6 . . . B5 . G5 .";
    let m_a2 = "/2 D6 . . A5 . . C6 . | B5 . . G5 . . D6 . | E6 . . . F6 . E6 D6 | C6 . . . . . = .";
    let m_b1 = "/2 F6 . . . D6 . . A5 | G5 . . . E5 . G5 . | A5 . . . . . F5 E5 | E5 . . . . . . =";
    let m_b2 = "/2 D6 . . . Bb5 . . F5 | G5 . . . C6 . E6 . | F6 . . . E6 . D6 . | C6 . . . A5 . . =";
    let m_c = "/2 Bb5 . . . D6 . . . | C6 . . . E6 . . . | D6 . . . F6 . . . | E6 . . . C#6 . . .";
    let m_out = "/8 D6 . A5 . . . . =";
    let bell = |t: &str| tag(parse(t, rows, Some(BELL)), b'8', 0x50);
    let echo_of = |cells: &[_]| tag(transpose(&echo(cells, 6, 40), 0, ECHO, 40), b'8', 0xd0);

    let pads = |ch: &[_]| [tag(hold(ch, BAR, 1, PAD, 44), b'8', 0x40), tag(hold(ch, BAR, 2, PAD, 40), b'8', 0xc0)];
    let bassline = |ch: &[_]| bass(&shift(ch, -24), BAR, "R.......5...R...", BASS, 56);
    let drips = |ch: &[_]| tag(arp(&shift(ch, 12), BAR, "a......a....a...", DRIP, 34, 4), b'8', 0xb0);
    let beat = drums("k.......k..g.... k.......k...g...", rows, DR);
    let shaker = hats("..h...h...h...hh", rows, SHAKER, 30);
    let empty = vec![littletracker_engine::Cell::EMPTY; rows];

    let (a1, a2, b1, b2, cc) = (bell(m_a1), bell(m_a2), bell(m_b1), bell(m_b2), bell(m_c));
    let [pa0, pa1] = pads(&a);
    let [pb0, pb1] = pads(&b);
    let [pc0, pc1] = pads(&c);

    // 0 intro: pads, drips, bass enters late
    section(&mut w, &[empty.clone(), empty.clone(), pa0.clone(), pa1.clone(), bass(&shift(&a, -24), BAR, "................", BASS, 50), drips(&a), empty.clone(), shaker.clone()]);
    // 1-2 theme
    section(&mut w, &[a1.clone(), echo_of(&a1), pa0.clone(), pa1.clone(), bassline(&a), drips(&a), beat.clone(), shaker.clone()]);
    section(&mut w, &[a2.clone(), echo_of(&a2), pa0.clone(), pa1.clone(), bassline(&a), drips(&a), beat.clone(), shaker.clone()]);
    // 3 second theme
    section(&mut w, &[b1.clone(), echo_of(&b1), pb0.clone(), pb1.clone(), bassline(&b), drips(&b), beat.clone(), shaker.clone()]);
    // 4 rising section
    section(&mut w, &[cc.clone(), echo_of(&cc), pc0, pc1, bass(&shift(&c, -24), BAR, "R...R...5...R...", BASS, 56), drips(&c), drums("k...k...k..gk...", rows, DR), hats("..h.", rows, SHAKER, 32)]);
    // 5-6 theme again, second theme variant
    section(&mut w, &[a1.clone(), echo_of(&a1), pa0.clone(), pa1.clone(), bassline(&a), drips(&a), beat.clone(), shaker.clone()]);
    section(&mut w, &[b2.clone(), echo_of(&b2), pb0, pb1, bassline(&b), drips(&b), beat, shaker.clone()]);
    // 7 outro, loops back to the theme
    let out = ramp(bell(m_out), 56, 20);
    section(&mut w, &[out.clone(), echo_of(&out), pa0, pa1, bass(&shift(&a, -24), BAR, "R...............", BASS, 44), drips(&a), empty, shaker]);
    w.loop_to(1);
}
