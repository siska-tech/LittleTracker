//! Host regression tests: demo determinism, format round trips, LTM1 vs
//! LTRK equivalence, rate independence of song length, fuzz smoke test.
use crate::info::{build_ltm1, HostBank};
use crate::render::{self, Options};
use crate::{demos, io};
use littletracker_engine::format::ltm1::{Bank, Ltm1};
use littletracker_engine::Quality;

fn short(rate: u32) -> Options {
    Options { rate, loops: 1, fade_ms: 0, tail_ms: 0, max_seconds: 8, quality: Quality::HIGH }
}

#[test]
fn demos_are_deterministic_and_round_trip() {
    for d in demos::DEMOS {
        let mut a = io::new_song();
        let mut b = io::new_song();
        (d.build)(&mut a);
        (d.build)(&mut b);
        let (ba, bb) = (io::ltrk_bytes(&a), io::ltrk_bytes(&b));
        assert_eq!(ba, bb, "{} differs between builds", d.title);
        let mut c = io::new_song();
        io::decode_ltrk(&ba, &mut c).unwrap();
        assert_eq!(io::ltrk_bytes(&c), ba, "{} LTRK round trip", d.title);
    }
}

#[test]
fn ltm1_plays_like_ltrk() {
    for d in demos::DEMOS {
        let mut s = io::new_song();
        (d.build)(&mut s);
        let (bytes, _) = build_ltm1(&[&s], &[], &[]).unwrap();
        let bank: Box<HostBank> = Box::new(Bank::new(Ltm1::open(&bytes).unwrap()).unwrap());
        let x = render::render(&*s, &short(16_000));
        let y = render::render(&bank.song(0).unwrap(), &short(16_000));
        assert_eq!(x.samples, y.samples, "{}", d.title);
    }
}

#[test]
fn renders_are_bit_identical_across_runs() {
    let mut s = io::new_song();
    (demos::DEMOS[2].build)(&mut s);
    let a = render::render(&*s, &short(22_050));
    let b = render::render(&*s, &short(22_050));
    assert_eq!(a.samples, b.samples);
}

#[test]
fn song_length_does_not_depend_on_rate() {
    // The clock is exact: one loop of a song lasts the same time at every rate.
    let mut s = io::new_song();
    (demos::DEMOS[1].build)(&mut s);
    let mut secs = vec![];
    for rate in [16_000, 22_050, 44_100, 48_000] {
        let o = Options { rate, loops: 1, fade_ms: 0, tail_ms: 0, max_seconds: 600, quality: Quality::LOW };
        let r = render::render(&*s, &o);
        secs.push(r.loop_frames[0] as f64 / rate as f64);
    }
    for w in secs.windows(2) {
        // Within one render block (256 frames at 16 kHz = 16 ms).
        assert!((w[0] - w[1]).abs() < 0.017, "{secs:?}");
    }
}

#[test]
fn bank_with_every_song_and_sfx() {
    let mut songs = vec![];
    for d in demos::DEMOS {
        let mut s = io::new_song();
        (d.build)(&mut s);
        songs.push(s);
    }
    let sfx = crate::game_demo::sfx_source();
    let specs: Vec<(usize, u8, u8)> = crate::game_demo::SFX.iter().enumerate().map(|(i, s)| (0, i as u8, s.priority)).collect();
    let refs: Vec<_> = songs.iter().map(|s| &**s).collect();
    let (bytes, st) = build_ltm1(&refs, &[&*sfx], &specs).unwrap();
    let f = Ltm1::open(&bytes).unwrap();
    assert_eq!(f.songs(), 5);
    assert_eq!(f.sfx_count() as usize, crate::game_demo::SFX.len());
    assert!(st.instruments < 64);
    for (i, d) in demos::DEMOS.iter().enumerate() {
        assert_eq!(f.title(i as u8), d.title);
    }
}

#[test]
fn analysis_detects_problems() {
    let rate = 16_000;
    let mut s = vec![0i16; rate as usize * 2 * 3];
    // Clipped square + DC + a 2.5 s hole.
    for (i, v) in s.iter_mut().enumerate() {
        let f = i / 2;
        *v = if f > 4000 && f < 44_000 { 0 } else if (f / 20) % 2 == 0 { 32767 } else { -20000 };
    }
    let a = render::analyze(rate, &s, &[]);
    let p = a.problems();
    assert!(p.iter().any(|m| m.contains("clipped")));
    assert!(p.iter().any(|m| m.contains("DC")));
    assert!(p.iter().any(|m| m.contains("silent gap")));
}

mod studio_text {
    use littletracker_studio::i18n::{help, Lang, S};
    use littletracker_studio::Face;

    fn face_data() -> Vec<u8> {
        crate::shots::face_bytes().expect("mixed.ldf in the repository")
    }

    #[test]
    fn every_ui_character_has_a_glyph() {
        let data = face_data();
        let face = Face::open(&data).unwrap();
        let mut missing = Vec::new();
        let mut check = |s: &str| {
            for c in s.chars() {
                if c != ' ' && face.glyph(c).is_none() && !missing.contains(&c) {
                    missing.push(c);
                }
            }
        };
        for l in Lang::ALL {
            check(l.name());
            for s in S::ALL {
                check(s.get(l));
            }
            for (k, v) in help(l) {
                check(k);
                check(v);
            }
        }
        assert!(missing.is_empty(), "glyphs missing from the face: {missing:?}");
    }

    #[test]
    fn hints_fit_the_bottom_bar() {
        let data = face_data();
        let face = Face::open(&data).unwrap();
        let hints = [S::HintPattern, S::HintSong, S::HintInst, S::WaveHint, S::HintMixer, S::HintFile, S::HintSettings, S::HintHelp];
        let mut bad = Vec::new();
        for l in Lang::ALL {
            for h in hints.iter().chain(S::ALL.iter().filter(|s| format!("{s:?}").len() > 0 && is_message(**s))) {
                let w = face.width(h.get(l));
                if w > 312 {
                    bad.push(format!("{l:?} {h:?} {w}px: {}", h.get(l)));
                }
            }
        }
        assert!(bad.is_empty(), "too wide:\n{}", bad.join("\n"));
    }

    fn is_message(s: S) -> bool {
        use S::*;
        matches!(
            s,
            Copied | ClipCut | Pasted | CutDone | Undone | Redone | NothingUndo | PoolFull | BankFull | NewPattern | Cloned | QuitAgain
                | PresetLoaded | Transposed | Saved | Loaded | Exported | Failed | BadFile | TooLarge | ReadOnly | KeepSong
                | Unsaved | Working | NewSong | EnterName
        )
    }

    #[test]
    fn labels_fit_their_columns() {
        let data = face_data();
        let face = Face::open(&data).unwrap();
        use S::*;
        // Instrument field labels share the row with a value (<= 120 px).
        let inst = [Name, Kind, Wave, Duty, Volume, Pan, Attack, Decay, Sustain, Release, Transpose, Finetune, Vibrato, Tremolo,
            Interp, FmCarrier, FmModulator, FmLevel, FmFeedback, ModEnv, Macro, Presets];
        // Song panel labels: 120 px. Help keys column: 104 px.
        let song = [Title, Author, Channels, Rows, Speed, Tempo, LoopTo, Volume];
        let mut bad = Vec::new();
        for l in Lang::ALL {
            for s in inst {
                if face.width(s.get(l)) > 120 {
                    bad.push(format!("inst {l:?} {s:?} {}", face.width(s.get(l))));
                }
            }
            for s in song {
                if face.width(s.get(l)) > 118 {
                    bad.push(format!("song {l:?} {s:?} {}", face.width(s.get(l))));
                }
            }
            // Help: a key that is too wide pushes its text to the next line.
            for (k, v) in help(l) {
                if face.width(k) > 312 || face.width(v) > 312 - littletracker_studio::screens::settings::HELP_TEXT_X {
                    bad.push(format!("help {l:?} {k} / {v}"));
                }
            }
        }
        assert!(bad.is_empty(), "too wide:\n{}", bad.join("\n"));
    }
}

mod studio_sim {
    use crate::shots::Sim;
    use littletracker_engine::song::NO_PATTERN;
    use littletracker_studio::{Key, KeyEvent};

    fn sim() -> Sim {
        let dir = std::env::temp_dir().join(format!("lt-sim-{}", std::process::id()));
        Sim::new(&dir)
    }

    #[test]
    fn note_entry_undo_redo() {
        let mut s = sim();
        s.ch(' '); // edit mode
        s.ch('q'); // C at octave 4
        let pat = s.song.orders[0][0];
        assert_ne!(pat, NO_PATTERN);
        let c = littletracker_studio::Studio::cell_at(&s.song, pat, 0);
        // The Q row plays one octave above the Z row.
        assert_eq!(c.note, 5 * 12 + 1);
        assert_eq!(s.studio.cur.row, 1);
        s.ctrl('z');
        assert_eq!(littletracker_studio::Studio::cell_at(&s.song, pat, 0).note, 0);
        s.ctrl('y');
        assert_eq!(littletracker_studio::Studio::cell_at(&s.song, pat, 0).note, 61);
    }

    #[test]
    fn copy_paste_and_transpose() {
        let mut s = sim();
        s.ch(' ');
        s.typ("qwe");
        s.press(Key::Home);
        for _ in 0..2 {
            s.key(KeyEvent::shift(Key::Down));
        }
        s.ctrl('b');
        s.press(Key::Tab);
        s.press(Key::Home);
        s.ctrl('v');
        let p1 = s.song.orders[0][1];
        assert_ne!(p1, NO_PATTERN);
        let notes: Vec<u8> = (0..3).map(|r| littletracker_studio::Studio::cell_at(&s.song, p1, r).note).collect();
        assert_eq!(notes, [61, 63, 65]);
        // Transpose the cursor cell up an octave.
        s.key(KeyEvent { shift: true, ..KeyEvent::ctrl(Key::Up) });
        assert_eq!(littletracker_studio::Studio::cell_at(&s.song, p1, 0).note, 73);
    }

    #[test]
    fn save_and_reload_round_trip() {
        let mut s = sim();
        s.ch(' ');
        s.typ("qwert");
        s.ctrl('s');
        assert!(!s.studio.modified, "saved");
        let bytes = crate::io::ltrk_bytes(&s.song);
        s.press(Key::F(6));
        let idx = (0..s.studio.file_count).find(|&i| s.studio.files[i as usize].name() == "SONG.LTR").expect("listed");
        s.studio.file_sel = idx;
        s.press(Key::Enter);
        assert_eq!(crate::io::ltrk_bytes(&s.song), bytes);
        assert_eq!(s.studio.screen, littletracker_studio::Screen::Pattern);
    }

    #[test]
    fn ui_key_fuzz_keeps_the_song_valid() {
        // 60,000 random key events on every screen (printable ASCII, all
        // special keys, F1..F10, Shift/Ctrl, key-up without key-down),
        // with time passing and file jobs running. Every 2,000 events the
        // song must still encode, decode and re-encode to the same bytes.
        let mut s = sim();
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        s.load(&here.join("../assets/songs/beyond-the-horizon.ltrk")).unwrap();
        let special = [
            Key::Up, Key::Down, Key::Left, Key::Right, Key::Enter, Key::Esc, Key::Tab, Key::Backspace, Key::Delete,
            Key::Home, Key::End, Key::PageUp, Key::PageDown,
        ];
        let mut x = 0x9e37_79b9u32;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x
        };
        for i in 0..60_000u32 {
            let r = next();
            let k = match r % 10 {
                0..=4 => Key::Char((0x20 + (r >> 8) % 95) as u8 as char),
                5..=7 => special[((r >> 8) % special.len() as u32) as usize],
                _ => Key::F(1 + ((r >> 8) % 10) as u8),
            };
            let ev = KeyEvent { shift: r & 0x1_0000 != 0, ctrl: r & 0x6_0000 == 0x6_0000, down: r & 0x80_0000 != 0 || r & 7 != 0, ..KeyEvent::press(k) };
            s.key(ev);
            if r & 0x7000 == 0 {
                s.run(1 + (r >> 20) % 40);
            }
            // Leave text entry now and then so other keys get tested too.
            if (s.studio.naming || s.studio.text_edit.is_some()) && r & 0x30 == 0 {
                s.press(Key::Esc);
            }
            s.studio.quit = false;
            if i % 2_000 == 1_999 {
                let a = crate::io::ltrk_bytes(&s.song);
                let mut back = crate::io::new_song();
                crate::io::decode_ltrk(&a, &mut back).unwrap_or_else(|e| panic!("event {i}: {e:?}"));
                assert_eq!(crate::io::ltrk_bytes(&back), a, "event {i}: round trip");
            }
        }
    }

    #[test]
    fn every_screen_paints_and_handles_keys_without_panicking() {
        let data = crate::shots::face_bytes().unwrap();
        let face = littletracker_studio::Face::open(&data).unwrap();
        let mut s = sim();
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        s.load(&here.join("../assets/songs/midnight-terminal.ltrk")).unwrap();
        let keys = [
            Key::Up, Key::Down, Key::Left, Key::Right, Key::Tab, Key::Enter, Key::Backspace, Key::Delete, Key::Home, Key::End,
            Key::PageUp, Key::PageDown, Key::Char('a'), Key::Char('+'), Key::Char('-'), Key::Char('5'), Key::Char(' '),
            Key::Char('q'), Key::Char('m'), Key::Char('v'),
        ];
        let mut x = 0x1234_5678u32;
        for f in 1..=8u8 {
            s.press(Key::F(f));
            for _ in 0..400 {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                let k = keys[(x % keys.len() as u32) as usize];
                let ev = KeyEvent { shift: x & 0x100 != 0, ctrl: x & 0x600 == 0x600, ..KeyEvent::press(k) };
                s.key(ev);
                s.key(KeyEvent::release(k));
                if s.studio.naming || s.studio.text_edit.is_some() {
                    s.press(Key::Esc);
                }
                s.studio.screen = littletracker_studio::Screen::ALL[f as usize - 1];
                s.run(5);
            }
            let _ = s.frame(&face);
        }
    }
}

#[test]
fn print_state_sizes() {
    use core::mem::size_of;
    println!("SIZE Engine4={} GameAudio12={} Bank64={}",
        size_of::<littletracker_engine::Engine<4>>(),
        size_of::<littletracker_engine::game::GameAudio<12>>(),
        size_of::<littletracker_engine::format::ltm1::Bank<'static, 64>>());
    println!("SIZE Song={} Studio={} Player={} Undo={} Clip={} Vis={} Decoder={}",
        size_of::<littletracker_engine::Song>(),
        size_of::<littletracker_studio::Studio>(),
        size_of::<littletracker_studio::app::StudioPlayer>(),
        size_of::<littletracker_studio::undo::Undo>(),
        size_of::<littletracker_studio::undo::Clip>(),
        size_of::<littletracker_studio::vis::Vis>(),
        size_of::<littletracker_engine::format::ltrk::Decoder>());
}

#[test]
fn output_does_not_depend_on_render_block_size() {
    // Tempo comes from frames produced only: any split of the same frames
    // gives the same bytes (UI load and STEP timing cannot move the music).
    let mut s = io::new_song();
    (demos::DEMOS[4].build)(&mut s);
    let frames = 16_000 * 12;
    let mut reference = vec![];
    for split in [128usize, 1, 7, 32, 333, 4096] {
        let mut p: Box<littletracker_engine::Player<12>> = Box::new(littletracker_engine::Player::new(16_000));
        p.play(&*s, 0, 0);
        let mut out = vec![0i16; frames * 2];
        let mut done = 0;
        let mut k = 0;
        while done < frames {
            // Vary the size around `split` so block edges never line up.
            let n = (split + k % 3).min(frames - done);
            p.render(&*s, &mut out[done * 2..(done + n) * 2]);
            done += n;
            k += 1;
        }
        if reference.is_empty() {
            reference = out;
        } else {
            assert!(out == reference, "split {split} differs");
        }
    }
}

#[test]
fn game_audio_does_not_depend_on_render_block_size() {
    use littletracker_engine::game::GameAudio;
    let songs: Vec<_> = demos::DEMOS[..2].iter().map(|d| {
        let mut s = io::new_song();
        (d.build)(&mut s);
        s
    }).collect();
    let refs: Vec<&littletracker_engine::Song> = songs.iter().map(|s| &**s).collect();
    let (bytes, _) = build_ltm1(&refs, &[], &[]).unwrap();
    let bank: Box<HostBank> = Box::new(Bank::new(Ltm1::open(&bytes).unwrap()).unwrap());
    let run = |split: usize| {
        let mut g: Box<GameAudio<12>> = Box::new(GameAudio::new(16_000, 8));
        g.play_music(&bank, 0, 300);
        let mut out = vec![0i16; 16_000 * 8 * 2];
        let mut done = 0;
        let mut k = 0;
        while done < out.len() / 2 {
            let n = (split + k % 3).min(out.len() / 2 - done);
            g.render(&bank, &bank, &mut out[done * 2..(done + n) * 2]);
            done += n;
            k += 1;
        }
        out
    };
    let a = run(128);
    assert!(a.iter().filter(|&&x| x != 0).count() > a.len() / 2, "music is audible");
    for split in [1, 31, 500] {
        assert!(run(split) == a, "split {split} differs");
    }
}

#[test]
fn one_hour_of_playback_stays_in_time_and_clean() {
    // Long run: 60 minutes of Silicon Dawn at 16 kHz in 128-frame blocks,
    // as the XAP plays it. The song keeps looping, the frame clock is exact,
    // and the last minute is still music with no DC offset or clipping.
    let mut s = io::new_song();
    (demos::DEMOS[0].build)(&mut s);
    let mut p: Box<littletracker_engine::Player<12>> = Box::new(littletracker_engine::Player::new(16_000));
    p.play(&*s, 0, 0);
    let total = 16_000u64 * 3600;
    let mut buf = [0i16; 256];
    let (mut sum, mut n, mut peak, mut nonzero) = (0i64, 0i64, 0i32, 0u64);
    let mut done = 0u64;
    while done < total {
        p.render(&*s, &mut buf);
        done += 128;
        if done > total - 16_000 * 60 {
            for v in buf {
                sum += v as i64;
                n += 1;
                peak = peak.max((v as i32).abs());
                nonzero += (v != 0) as u64;
            }
        }
    }
    let m = p.engine.take_meters();
    assert!(p.playing && !p.seq.ended, "still playing after an hour");
    assert!(p.seq.loops >= 40, "looped {} times", p.seq.loops);
    assert!(p.frames >= total && p.frames < total + 32, "frame clock {}", p.frames);
    assert_eq!(m.clipped, 0, "clipping in an hour");
    assert!(nonzero > n as u64 / 2, "last minute is audible");
    assert!((sum / n).abs() < 8, "DC offset {} LSB", sum / n);
    assert!(peak < 32767);
}

/// Fraction (dB) of a tone's energy that lies off its harmonics: aliasing
/// (and noise) for a pitched PSG voice at 16 kHz. Radix-2 FFT, Hann window.
fn off_harmonic_db(samples: &[f64], rate: f64, f0: f64) -> f64 {
    let n = samples.len();
    assert!(n.is_power_of_two());
    let mut re: Vec<f64> = samples.iter().enumerate().map(|(i, v)| v * (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos())).collect();
    let mut im = vec![0.0; n];
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f64::consts::PI / len as f64;
        for s in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (c, sn) = ((ang * k as f64).cos(), (ang * k as f64).sin());
                let (a, b) = (s + k, s + k + len / 2);
                let (tr, ti) = (re[b] * c - im[b] * sn, re[b] * sn + im[b] * c);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
    let (mut on, mut off) = (0.0, 0.0);
    for k in 1..n / 2 {
        let f = k as f64 * rate / n as f64;
        let p = re[k] * re[k] + im[k] * im[k];
        let h = (f / f0).round();
        if h >= 1.0 && (f - h * f0).abs() < 3.0 * rate / n as f64 {
            on += p;
        } else {
            off += p;
        }
    }
    10.0 * (off / on).log10()
}

#[test]
fn polyblep_reduces_aliasing() {
    // A plain saw and a 25 % pulse at A6 (1760 Hz) and E7 (2637 Hz) on a
    // 16 kHz engine: many harmonics fold back. High quality (PolyBLEP)
    // must put clearly less energy between the harmonics than Low.
    use littletracker_engine::{Instrument, Kind, Waveform, Adsr, Quality};
    for (wave, duty, name) in [(Waveform::Saw, 128u8, "saw"), (Waveform::Pulse, 64, "pulse 25%")] {
        for (note, f0) in [(82u8, 1760.0f64), (89, 2637.02)] {
            let mut db = [0.0; 2];
            for (qi, q) in [Quality::HIGH, Quality::LOW].into_iter().enumerate() {
                let mut s = io::new_song();
                let mut inst = Instrument::named("t");
                inst.kind = Kind::Psg;
                inst.wave = wave as u8;
                inst.duty = duty;
                inst.adsr = Adsr::new(0, 0, 127, 0);
                s.instruments[0] = inst;
                let mut p: Box<littletracker_engine::Player<12>> = Box::new(littletracker_engine::Player::new(16_000));
                p.engine.quality = q;
                p.preview_on(&*s, 0, 0, note);
                let mut out = vec![0i16; 2 * (2048 + 16_384)];
                p.render(&*s, &mut out);
                let mono: Vec<f64> = out[2 * 2048..].chunks(2).map(|c| c[0] as f64 / 32768.0).collect();
                db[qi] = off_harmonic_db(&mono, 16_000.0, f0);
            }
            println!("ALIAS {name:<10} {f0:7.1} Hz  high {:6.1} dB  low {:6.1} dB  ({:+.1} dB)", db[0], db[1], db[0] - db[1]);
            assert!(db[0] + 6.0 < db[1], "{name} {f0} Hz: high {:.1} dB, low {:.1} dB", db[0], db[1]);
        }
    }
}

#[test]
fn oscilloscope_spans_the_full_width() {
    // The trace must reach the right edge of the panel (it used to stop at
    // x = 260 because only SCOPE = 256 columns were drawn).
    let data = crate::shots::face_bytes().unwrap();
    let face = littletracker_studio::Face::open(&data).unwrap();
    let mut s = crate::shots::Sim::new(&std::env::temp_dir().join(format!("lt-scope-{}", std::process::id())));
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    s.load(&here.join("../assets/songs/iron-colossus.ltrk")).unwrap();
    s.studio.screen = littletracker_studio::Screen::Mixer;
    s.studio.vis_mode = 0;
    s.press(littletracker_studio::Key::Enter);
    s.run(3000);
    let accent = s.studio.theme().accent;
    let px = s.frame(&face);
    let w = 320usize;
    let lit = |x: usize| (140..290).any(|y| px[y * w + x] == accent);
    let cols: Vec<usize> = (4..316).filter(|&x| lit(x)).collect();
    assert!(cols.len() > 290, "trace covers {} of 312 columns", cols.len());
    assert!(*cols.last().unwrap() >= 314, "trace ends at x = {}", cols.last().unwrap());
}
