//! "Midnight Terminal" — night-time synthwave in F minor, 100 BPM.
//! Saw lead with vibrato, FM electric piano, string pads, 16th arpeggios.
//! Original composition for LittleTracker (CC0).
use super::common::*;
use crate::dsl::{chords, parse, Writer};
use littletracker_engine::presets::preset;
use littletracker_engine::{Adsr, Info, Song};

const LEAD: u8 = 0;
const EP: u8 = 1;
const BASS: u8 = 2;
const KICK: u8 = 3;
const SNARE: u8 = 4;
const HAT: u8 = 5;
const STRINGS: u8 = 6;
const ARP: u8 = 7;
const CRASH: u8 = 8;
const DR: (u8, u8, u8, u8) = (KICK, SNARE, KICK, CRASH);

pub fn build(song: &mut Song) {
    let info = Info { channels: 8, rows: 64, speed: 6, bpm: 100, ..Info::DEFAULT };
    let mut w = Writer::new(song, "Midnight Terminal", "LittleTracker demo", info);
    w.instrument(LEAD as usize, {
        let mut i = preset(0);
        i.volume = 40;
        i
    });
    w.instrument(EP as usize, {
        let mut i = preset(14);
        i.volume = 40;
        i
    });
    w.instrument(BASS as usize, {
        let mut i = preset(1);
        i.set_name("Night Bass");
        i.wave = littletracker_engine::Waveform::Saw as u8;
        i.macros = [littletracker_engine::Macro::OFF; 5];
        i.adsr = Adsr::new(1, 70, 64, 30);
        i.volume = 50;
        i
    });
    w.instrument(KICK as usize, preset(7));
    w.instrument(SNARE as usize, {
        let mut i = preset(8);
        i.adsr = Adsr::new(1, 80, 0, 60);
        i
    });
    w.instrument(HAT as usize, {
        let mut i = preset(9);
        i.volume = 26;
        i
    });
    w.instrument(STRINGS as usize, {
        let mut i = preset(17);
        i.volume = 28;
        i
    });
    w.instrument(ARP as usize, {
        let mut i = preset(5);
        i.volume = 30;
        i
    });
    w.instrument(CRASH as usize, {
        let mut i = preset(10);
        i.set_name("Crash");
        i.adsr = Adsr::new(1, 96, 0, 80);
        i.volume = 26;
        i
    });

    let rows = w.rows();
    let a = chords("Fm7 Dbmaj7 Eb Cm7", 4);
    let b = chords("Bbm7 Fm7 Dbmaj7 C", 4);

    let m_a1 = "/2 C5 . . . . . Eb5 . | F5 . . . Eb5 . C5 . | Bb4 . . . . . G4 . | C5 . . . . . = .";
    let m_a2 = "/2 C5 . . . . . Eb5 . | F5 . . . Ab5 . G5 . | Eb5 . . . G5 . Bb5 . | G5 . . . . . = .";
    let m_b1 = "/2 Db5 . . . F5 . Ab5 . | C6 . . . . . Ab5 . | F5 . . . . . Eb5 . | E5 . . . . . G5 .";
    let m_b2 = "/2 Db5 . . . F5 . Ab5 . | C6 . . . Db6 . C6 . | Ab5 . . . F5 . Ab5 . | G5 . . . E5 . . =";
    let lead = |t: &str| tag(parse(t, rows, Some(LEAD)), b'8', 0x78);

    let ep = |c: &[_]| tag(arp(c, BAR, "A..a..a.A..a..a.", EP, 40, 4), b'8', 0x58);
    let bassline = |c: &[_]| bass(&shift(c, -24), BAR, "R.R.R.R.R.R.O.R.", BASS, 56);
    let pad = |c: &[_]| [tag(hold(c, BAR, 0, STRINGS, 40), b'8', 0x30), tag(hold(c, BAR, 2, STRINGS, 36), b'8', 0xd0)];
    let arp16 = |c: &[_]| tag(arp(&shift(c, 12), BAR, "aaaa", ARP, 26, 4), b'8', 0xb8);
    let beat = "k...s.....k.s... k...s.....k.s... k...s.....k.s... k...s...k.k.s.SS";
    let hat = "h.H.h.H.h.H.h.Ho";
    let crash = |mut v: Vec<littletracker_engine::Cell>| {
        v[0] = crate::dsl::nv(61, CRASH, 44);
        v
    };
    let empty = vec![littletracker_engine::Cell::EMPTY; rows];
    let [pa0, pa1] = pad(&a);
    let [pb0, pb1] = pad(&b);
    let (a1, a2, b1, b2) = (lead(m_a1), lead(m_a2), lead(m_b1), lead(m_b2));

    // 0 intro: pads, arpeggio and a four-on-the-floor kick
    section(&mut w, &[empty.clone(), empty.clone(), empty.clone(), drums("k...k...k...k...", rows, DR), empty.clone(), pa0.clone(), arp16(&a), pa1.clone()]);
    // 1-4 verse and chorus
    section(&mut w, &[a1.clone(), ep(&a), bassline(&a), crash(drums(beat, rows, DR)), hats(hat, rows, HAT, 32), pa0.clone(), arp16(&a), pa1.clone()]);
    section(&mut w, &[a2.clone(), ep(&a), bassline(&a), drums(beat, rows, DR), hats(hat, rows, HAT, 32), pa0.clone(), arp16(&a), pa1.clone()]);
    section(&mut w, &[b1.clone(), ep(&b), bassline(&b), crash(drums(beat, rows, DR)), hats("hhHh", rows, HAT, 30), pb0.clone(), arp16(&b), pb1.clone()]);
    section(&mut w, &[b2.clone(), ep(&b), bassline(&b), drums(beat, rows, DR), hats("hhHh", rows, HAT, 30), pb0.clone(), arp16(&b), pb1.clone()]);
    // 5 breakdown: no drums, the lead echoes itself an octave down
    let echoed = tag(transpose(&echo(&a2, 3, 24), -12, LEAD, 24), b'8', 0xc0);
    section(&mut w, &[a2.clone(), echoed, bass(&shift(&a, -24), BAR, "R.......R.......", BASS, 48), empty.clone(), hats("....h.......h...", rows, HAT, 24), pa0, arp16(&a), pa1]);
    // 6-7 chorus again, then loop to the verse
    section(&mut w, &[b1, ep(&b), bassline(&b), crash(drums(beat, rows, DR)), hats("hhHh", rows, HAT, 30), pb0.clone(), arp16(&b), pb1.clone()]);
    section(&mut w, &[b2, ep(&b), bassline(&b), drums(beat, rows, DR), hats("hhHh", rows, HAT, 30), pb0, arp16(&b), pb1]);
    w.loop_to(1);
}
