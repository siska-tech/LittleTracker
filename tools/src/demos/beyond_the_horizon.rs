//! "Beyond the Horizon" — hopeful ending/credits anthem in G major,
//! 120 BPM, eight channels. Plays once and ends on a held G chord (no
//! loop), so it also exercises the end-of-song path.
//! Original composition for LittleTracker (CC0).
use super::common::*;
use crate::dsl::{chords, nv, parse, Writer};
use littletracker_engine::presets::preset;
use littletracker_engine::song::NO_LOOP;
use littletracker_engine::{Adsr, Cell, Info, Song};

const LEAD: u8 = 0;
const HARM: u8 = 1;
const PAD: u8 = 2;
const BASS: u8 = 3;
const KICK: u8 = 4;
const SNARE: u8 = 5;
const HAT: u8 = 6;
const ARP: u8 = 7;
const BELL: u8 = 8;
const CRASH: u8 = 9;
const TOM: u8 = 10;
const DR: (u8, u8, u8, u8) = (KICK, SNARE, TOM, CRASH);
/// G major pitch classes, ascending from C.
const G_MAJOR: [i32; 7] = [0, 2, 4, 6, 7, 9, 11];

pub fn build(song: &mut Song) {
    let info = Info { channels: 8, rows: 64, speed: 6, bpm: 120, ..Info::DEFAULT };
    let mut w = Writer::new(song, "Beyond the Horizon", "LittleTracker demo", info);
    w.instrument(LEAD as usize, {
        let mut i = preset(15);
        i.set_name("Horizon Lead");
        i.duty = 64;
        i.macros = [littletracker_engine::Macro::OFF; 5];
        i.adsr = Adsr::new(4, 70, 104, 50);
        i.volume = 42;
        i
    });
    w.instrument(HARM as usize, {
        let mut i = preset(17);
        i.volume = 30;
        i
    });
    w.instrument(PAD as usize, {
        let mut i = preset(2);
        i.volume = 30;
        i
    });
    w.instrument(BASS as usize, {
        let mut i = preset(16);
        i.volume = 52;
        i
    });
    w.instrument(KICK as usize, preset(7));
    w.instrument(SNARE as usize, preset(8));
    w.instrument(HAT as usize, {
        let mut i = preset(9);
        i.volume = 28;
        i
    });
    w.instrument(ARP as usize, {
        let mut i = preset(5);
        i.volume = 28;
        i
    });
    w.instrument(BELL as usize, {
        let mut i = preset(3);
        i.volume = 34;
        i
    });
    w.instrument(CRASH as usize, {
        let mut i = preset(10);
        i.set_name("Crash");
        i.adsr = Adsr::new(1, 98, 0, 84);
        i.volume = 30;
        i
    });
    w.instrument(TOM as usize, preset(18));

    let rows = w.rows();
    let v = chords("G D Em C", 4);
    let c1 = chords("C D Bm Em", 4);
    let c2 = chords("C D G G", 4);
    let br = chords("Am Em C D", 4);
    let end = chords("C D G G", 4);

    let m_v1 = "/2 B4 . . . D5 . G5 . | F#5 . . . E5 . D5 . | E5 . . . G5 . B5 . | A5 . . . G5 . E5 .";
    let m_v2 = "/2 B4 . . . D5 . G5 . | A5 . . . B5 . A5 . | G5 . . . E5 . G5 . | A5 . . . . . = .";
    let m_c1 = "/2 G5 . . . . . A5 B5 | A5 . . . . . F#5 D5 | D5 . . . F#5 . B5 . | B5 . . . A5 . G5 .";
    let m_c2 = "/2 E5 . . . G5 . C6 . | B5 . . . A5 . F#5 . | G5 . . . . . . . | . . . . . . = .";
    let m_br = "/4 C5 . E5 . | B4 . G4 . | C5 . G5 . | F#5 . A5 .";
    let m_end = "/2 E5 . . . G5 . C6 . | B5 . . . A5 . F#5 . | G5 . . . . . . . | . . . . . . . .";
    let lead = |t: &str| tag(parse(t, rows, Some(LEAD)), b'8', 0x70);
    let harm = |c: &[Cell]| tag(diatonic(c, -2, &G_MAJOR, HARM, 36), b'8', 0xa0);

    let pad = |c: &[_]| tag(hold(c, BAR, 1, PAD, 40), b'8', 0x40);
    let bassline = |c: &[_]| bass(&shift(c, -24), BAR, "R...R.r.R...5.r.", BASS, 58);
    let arp16 = |c: &[_]| tag(arp(c, BAR, "aaaa", ARP, 26, 5), b'8', 0xc8);
    let beat = "k...s...k.k.s... k...s...k.k.s... k...s...k.k.s... k...s...k.s.ssSS";
    let hat = "h.H.h.H.h.H.h.H.";
    let crash = |mut v: Vec<Cell>| {
        v[0] = nv(61, CRASH, 44);
        v
    };
    let empty = vec![Cell::EMPTY; rows];
    let (v1, v2, cc1, cc2, bb) = (lead(m_v1), lead(m_v2), lead(m_c1), lead(m_c2), lead(m_br));
    // A bell counter-melody for the last choruses.
    let bell = tag(parse("/4 D6 . B5 . | A5 . F#5 . | F#6 . D6 . | E6 . B5 .", rows, Some(BELL)), b'8', 0xb0);
    let bell2 = tag(parse("/4 G6 . E6 . | F#6 . D6 . | D6 . B5 . | . . = .", rows, Some(BELL)), b'8', 0xb0);

    // 0 intro: pad, arpeggio, bell
    let intro_bell = tag(parse("/8 B5 . A5 . G5 . E5 .", rows, Some(BELL)), b'8', 0xb0);
    section(&mut w, &[empty.clone(), empty.clone(), pad(&v), bass(&shift(&v, -24), BAR, "R...............", BASS, 48), empty.clone(), hats("........h.......", rows, HAT, 24), arp16(&v), intro_bell]);
    // 1-2 verse
    section(&mut w, &[v1.clone(), harm(&v1), pad(&v), bassline(&v), crash(drums("k.......s.......", rows, DR)), hats(hat, rows, HAT, 30), arp16(&v), empty.clone()]);
    section(&mut w, &[v2.clone(), harm(&v2), pad(&v), bassline(&v), drums(beat, rows, DR), hats(hat, rows, HAT, 30), arp16(&v), empty.clone()]);
    // 3-4 chorus
    section(&mut w, &[cc1.clone(), harm(&cc1), pad(&c1), bassline(&c1), crash(drums(beat, rows, DR)), hats("hhHh", rows, HAT, 30), arp16(&c1), empty.clone()]);
    section(&mut w, &[cc2.clone(), harm(&cc2), pad(&c2), bassline(&c2), drums(beat, rows, DR), hats("hhHh", rows, HAT, 30), arp16(&c2), empty.clone()]);
    // 5 bridge, half time, toms build at the end
    let bdrums = drums("k.......s....... k.......s....... k.......s....... t.t.t.t.T.T.TTTT", rows, DR);
    section(&mut w, &[bb.clone(), harm(&bb), pad(&br), bass(&shift(&br, -24), BAR, "R.......R.......", BASS, 52), bdrums, hats("h...", rows, HAT, 26), arp16(&br), empty.clone()]);
    // 6-7 final choruses with the bell counter-melody
    section(&mut w, &[cc1.clone(), harm(&cc1), pad(&c1), bassline(&c1), crash(drums(beat, rows, DR)), hats("hhHh", rows, HAT, 32), arp16(&c1), bell]);
    section(&mut w, &[cc2, harm(&lead(m_c2)), pad(&c2), bassline(&c2), drums(beat, rows, DR), hats("hhHh", rows, HAT, 32), arp16(&c2), bell2]);
    // 8 ending: last phrase, then a held G chord that rings out
    let ending = lead(m_end);
    let mut last_drums = drums("k...s...k.k.s... k...s...k.s.ssSS ................ ................", rows, DR);
    last_drums[32] = nv(25, KICK, 64);
    last_drums[33] = nv(61, CRASH, 50);
    let mut arp_end = arp16(&end);
    for c in arp_end.iter_mut().skip(40) {
        *c = Cell::EMPTY;
    }
    arp_end[40] = Cell { note: littletracker_engine::song::NOTE_OFF, ..Cell::EMPTY };
    let mut bass_end = bass(&shift(&end, -24), BAR, "R...R.r.R...5.r.", BASS, 58);
    for c in bass_end.iter_mut().skip(33) {
        *c = Cell::EMPTY;
    }
    // Final row: release everything so the song ends on the decays.
    let fin = |mut v: Vec<Cell>| {
        v[63] = Cell { note: littletracker_engine::song::NOTE_OFF, ..Cell::EMPTY };
        v
    };
    section(
        &mut w,
        &[
            fin(ending.clone()),
            fin(harm(&ending)),
            fin(pad(&end)),
            fin(bass_end),
            last_drums,
            hats("h.H.h.H.h.H.h.H. h.H.h.H.h.H.h.H. ................ ................", rows, HAT, 30),
            arp_end,
            fin(tag(parse("/16 . . G6 .", rows, Some(BELL)), b'8', 0xb0)),
        ],
    );
    w.loop_to(NO_LOOP);
}
