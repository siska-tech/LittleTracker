//! "Silicon Dawn" — bright chiptune opener, A minor / C major, 150 BPM.
//! Original composition for LittleTracker (CC0, see ASSET-LICENSES.md).
use super::common::*;
use crate::dsl::{chords, parse, Writer};
use littletracker_engine::presets::preset;
use littletracker_engine::{Adsr, Info, Song};

const LEAD: u8 = 0;
const KEYS: u8 = 1;
const BASS: u8 = 2;
const KICK: u8 = 3;
const SNARE: u8 = 4;
const HAT: u8 = 5;
const PLUCK: u8 = 6;
const TOM: u8 = 7;
const CRASH: u8 = 8;
const DR: (u8, u8, u8, u8) = (KICK, SNARE, TOM, CRASH);

pub fn build(song: &mut Song) {
    let info = Info { channels: 6, rows: 64, speed: 6, bpm: 150, ..Info::DEFAULT };
    let mut w = Writer::new(song, "Silicon Dawn", "LittleTracker demo", info);
    w.instrument(LEAD as usize, preset(15));
    w.instrument(KEYS as usize, {
        let mut i = preset(13);
        i.volume = 34;
        i
    });
    w.instrument(BASS as usize, preset(1));
    w.instrument(KICK as usize, preset(7));
    w.instrument(SNARE as usize, preset(8));
    w.instrument(HAT as usize, preset(9));
    w.instrument(PLUCK as usize, {
        let mut i = preset(5);
        i.volume = 40;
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

    let rows = w.rows();
    let verse = chords("Am F C G", 3);
    let chorus = chords("F G Em Am", 3);
    let chorus2 = chords("F G Am E", 3);
    let bridge = chords("Dm G C Am", 3);
    let breakdown = chords("Dm E F E", 3);

    // Lead melodies, eighth notes (/2). '.' sustains, '=' releases.
    let a1 = "/2 E5 . . A4 C5 . E5 . | F5 . E5 . C5 . A4 . | G4 . C5 . E5 . G5 . | F5 . E5 D5 . . B4 .";
    let a2 = "/2 E5 . . A4 C5 . E5 . | A5 . G5 . F5 . E5 . | G5 . E5 . C5 . E5 D5 | B4 . C5 . D5 . . =";
    let b1 = "/2 C6 . . . A5 . C6 . | D6 . . . B5 . G5 . | E6 . . . D6 . B5 . | C6 . . . . . A5 B5";
    let b2 = "/2 C6 . . . A5 . C6 . | D6 . . . G6 . F6 . | E6 . D6 . C6 . B5 . | G#5 . . . B5 . . =";
    let c1 = "/16 F5 G5,310 E5,310 A5,310";
    let lead = |t: &str| tag(parse(t, rows, Some(LEAD)), b'8', 0x68);
    let lead_a1 = lead(a1);
    let lead_a2 = lead(a2);
    let lead_b1 = lead(b1);
    let lead_b2 = lead(b2);
    let lead_c1 = lead(c1);
    // Breakdown: sixteenth-note broken chords over two octaves.
    let lead_c2 = tag(arp(&chords("Dm E F E", 4), BAR, "a", LEAD, 40, 6), b'8', 0x68);
    // Outro: the opening phrase once more, fading.
    let lead_out = ramp(lead(a1), 64, 8);

    let keys = |c: &[_]| tag(stabs(c, BAR, ". . x . . . x . . . x . . x . .", KEYS, 40), b'8', 0xa0);
    let bassline = |c: &[_]| bass(c, BAR, "R.r.O.r.R.r.O.5.", BASS, 60);
    let beat = "k...s...k.k.s... k...s...k.k.s... k...s...k.k.s... k...s...k.s.S.SS";
    let beat2 = "k...s...k.k.s..k k...s...k.k.s... k...s...k.k.s..k k...s.k.s.ttTTTT";
    let hat = "h.H.h.H.h.H.h.Ho";
    let crash_row = |mut v: Vec<_>| {
        v[0] = crate::dsl::nv(61, CRASH, 44);
        v
    };

    let intro_arp = tag(arp(&verse, BAR, "a.aaa.aaa.aaa.aa", PLUCK, 44, 5), b'8', 0xa0);
    let intro_bass = bass(&verse, BAR, "R...........R...", BASS, 44);
    let intro_hat = hats("....h.......h...", rows, HAT, 30);

    // Columns per section: [lead, keys, bass, drums, hats, echo/arp]
    let sec = |w: &mut Writer, cols: [Vec<_>; 6]| {
        let ids: Vec<u8> = cols.iter().map(|c| w.column(c)).collect();
        w.order(&ids);
    };
    let empty = vec![littletracker_engine::Cell::EMPTY; rows];

    // 0 intro
    sec(&mut w, [empty.clone(), empty.clone(), intro_bass.clone(), drums("k...............", rows, DR), intro_hat, intro_arp.clone()]);
    // 1-2 verse
    sec(
        &mut w,
        [
            lead_a1.clone(),
            keys(&verse),
            bassline(&verse),
            crash_row(drums(beat, rows, DR)),
            hats(hat, rows, HAT, 36),
            tag(echo(&lead_a1, 3, 18), b'8', 0xc0),
        ],
    );
    sec(&mut w, [lead_a2.clone(), keys(&verse), bassline(&verse), drums(beat, rows, DR), hats(hat, rows, HAT, 36), tag(echo(&lead_a2, 3, 18), b'8', 0xc0)]);
    // 3-4 chorus
    let chorus_arp = |c: &[_]| tag(arp(c, BAR, "aaaa", PLUCK, 30, 4), b'8', 0xc0);
    sec(&mut w, [lead_b1.clone(), keys(&chorus), bassline(&chorus), crash_row(drums(beat, rows, DR)), hats("hhHh", rows, HAT, 34), chorus_arp(&chorus)]);
    sec(&mut w, [lead_b2.clone(), keys(&chorus2), bassline(&chorus2), drums(beat2, rows, DR), hats("hhHh", rows, HAT, 34), chorus_arp(&chorus2)]);
    // 5 bridge: half-time, held lead with portamento
    sec(
        &mut w,
        [
            lead_c1,
            tag(arp(&bridge, BAR, "a.a.a.a.a.a.a.a.", KEYS, 40, 4), b'8', 0xa0),
            bass(&bridge, BAR, "R.......5.......", BASS, 56),
            crash_row(drums("k.......s.......", rows, DR)),
            hats("h...H...h...H...", rows, HAT, 30),
            intro_arp.clone(),
        ],
    );
    // 6 breakdown
    sec(
        &mut w,
        [
            lead_c2,
            keys(&breakdown),
            bass(&breakdown, BAR, "RRRRRRRRRRRRRRRR", BASS, 50),
            drums("k.k.s.k.k.k.s.k. k.k.s.k.k.k.s.k. k.k.s.k.k.k.s.k. k.k.s.k.SSSSTTtt", rows, DR),
            hats("hHhH", rows, HAT, 34),
            empty.clone(),
        ],
    );
    // 7-9 verse + chorus again
    sec(&mut w, [lead_a1.clone(), keys(&verse), bassline(&verse), crash_row(drums(beat, rows, DR)), hats(hat, rows, HAT, 36), tag(echo(&lead_a1, 3, 18), b'8', 0xc0)]);
    sec(&mut w, [lead_b1, keys(&chorus), bassline(&chorus), crash_row(drums(beat, rows, DR)), hats("hhHh", rows, HAT, 34), chorus_arp(&chorus)]);
    sec(&mut w, [lead_b2, keys(&chorus2), bassline(&chorus2), drums(beat2, rows, DR), hats("hhHh", rows, HAT, 34), chorus_arp(&chorus2)]);
    // 10 outro, then loop to the first verse
    sec(&mut w, [lead_out, keys(&verse), bass(&verse, BAR, "R.......R.......", BASS, 50), crash_row(drums("k...s...k...s...", rows, DR)), hats(hat, rows, HAT, 28), intro_arp]);
    w.loop_to(1);
}
