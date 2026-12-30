//! Sound effects for the demo bank and the game-audio scenarios that
//! exercise `GameAudio` (BGM, SFX, both, song switch, fade, boss
//! transition). `lttool game-demo <dir>` renders each scenario to WAV and
//! writes an event log.
use crate::dsl::Writer;
use crate::info::{build_ltm1, HostBank};
use crate::io;
use crate::Args;
use littletracker_engine::format::ltm1::{Bank, Ltm1};
use littletracker_engine::game::GameAudio;
use littletracker_engine::{presets, Info, Song};
use std::fmt::Write as _;
use std::path::Path;

pub struct SfxDef {
    pub name: &'static str,
    pub priority: u8,
    pub text: &'static str,
}

/// Instruments in the SFX source song use preset numbering (`i<n>`).
pub const SFX: &[SfxDef] = &[
    SfxDef { name: "Jump", priority: 40, text: "C4,i15,110 . . . . . . . =" },
    SfxDef { name: "Coin", priority: 50, text: "B5,i19 . . . . . . . . . . . =" },
    SfxDef { name: "Laser", priority: 60, text: "C6,i11 . . . . . . . . =" },
    SfxDef { name: "Explosion", priority: 120, text: "C4,i12 . . . . . . . . . . . . . . . . . . . . . . . =" },
    SfxDef { name: "Hit", priority: 80, text: "G3,i8 . . C2,i7 . . . =" },
    SfxDef { name: "Power-up", priority: 100, text: "C4,i15 E4 G4 C5 E5 G5 C6 . . . . =" },
    SfxDef { name: "Menu move", priority: 20, text: "E6,i15,v40 . ^" },
    SfxDef { name: "Menu select", priority: 30, text: "C6,i15,v48 . G6 . . . . =" },
    SfxDef { name: "Alarm", priority: 200, text: "A4,i6 . . . E5 . . . A4 . . . E5 . . . A4 . . . E5 . . . =" },
];

/// The SFX source song: one column per effect, pattern id = SFX index.
pub fn sfx_source() -> Box<Song> {
    let mut song = io::new_song();
    let info = Info { channels: 1, rows: 32, speed: 2, bpm: 150, ..Info::DEFAULT };
    let mut w = Writer::new(&mut song, "Demo SFX", "LittleTracker demo", info);
    for k in 0..presets::COUNT {
        w.instrument(k, presets::preset(k));
    }
    for (i, s) in SFX.iter().enumerate() {
        let cells = crate::dsl::parse(s.text, 32, None);
        let id = w.column(&cells);
        assert_eq!(id as usize, i, "SFX columns must be distinct");
    }
    w.loop_to(littletracker_engine::song::NO_LOOP);
    drop(w);
    song
}

type Game = GameAudio<12>;

struct Scenario {
    file: &'static str,
    title: &'static str,
    seconds: u32,
    /// (time ms, action)
    script: &'static [(u32, Action)],
}

#[derive(Clone, Copy)]
enum Action {
    Play(u8, u32),
    Crossfade(u8, u32),
    Stop(u32),
    Fade(u8, u32),
    Sfx(u8, u8),
    Pause(bool),
    Loop(bool),
}

use Action::*;

// Songs in the bank: 0 Silicon Dawn, 1 Crystal Cavern, 2 Iron Colossus,
// 3 Midnight Terminal, 4 Beyond the Horizon. SFX ids follow `SFX`.
const SCENARIOS: &[Scenario] = &[
    Scenario { file: "01-bgm-only", title: "BGM only", seconds: 20, script: &[(0, Play(0, 0))] },
    Scenario {
        file: "02-sfx-only",
        title: "SFX only (every effect, then a burst that forces voice stealing)",
        seconds: 12,
        script: &[
            (0, Sfx(0, 0)),
            (700, Sfx(1, 0)),
            (1400, Sfx(2, 0)),
            (2100, Sfx(3, 0)),
            (3300, Sfx(4, 0)),
            (4000, Sfx(5, 0)),
            (4900, Sfx(6, 0)),
            (5300, Sfx(7, 0)),
            (6000, Sfx(8, 0)),
            (8000, Sfx(1, 0)),
            (8050, Sfx(2, 0)),
            (8100, Sfx(0, 0)),
            (8150, Sfx(6, 0)),
            (8200, Sfx(3, 0)),
            (8250, Sfx(1, 0)),
        ],
    },
    Scenario {
        file: "03-bgm-and-sfx",
        title: "BGM + SFX with ducking on the explosion",
        seconds: 16,
        script: &[
            (0, Play(0, 0)),
            (2000, Sfx(0, 0)),
            (2600, Sfx(1, 0)),
            (3200, Sfx(1, 0)),
            (4500, Sfx(2, 0)),
            (4800, Sfx(2, 0)),
            (6000, Sfx(3, 140)),
            (9000, Sfx(5, 0)),
            (11000, Sfx(4, 0)),
            (13000, Sfx(7, 0)),
        ],
    },
    Scenario {
        file: "04-song-switch",
        title: "Event song switch: field theme to cave theme (crossfade)",
        seconds: 22,
        script: &[(0, Play(0, 0)), (9000, Crossfade(1, 3000))],
    },
    Scenario {
        file: "05-fade-out",
        title: "Music fade-out over 4 s, pause/resume",
        seconds: 14,
        script: &[(0, Play(3, 500)), (4000, Pause(true)), (5000, Pause(false)), (8000, Stop(4000))],
    },
    Scenario {
        file: "06-boss-transition",
        title: "Boss transition: cave theme dips, alarm, boss theme",
        seconds: 24,
        script: &[
            (0, Play(1, 0)),
            (7000, Fade(90, 800)),
            (7600, Sfx(8, 160)),
            (9000, Stop(600)),
            (9800, Play(2, 0)),
            (14000, Sfx(3, 120)),
            (18000, Sfx(4, 0)),
        ],
    },
    Scenario { file: "07-no-loop-ending", title: "Ending theme played once (loop off)", seconds: 100, script: &[(0, Loop(false)), (0, Play(4, 0))] },
];

pub fn cmd_game_demo(a: &Args) -> Result<(), String> {
    let [dir] = &a.pos[..] else { return Err("game-demo <out-dir>".into()) };
    let dir = Path::new(dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let rate: u32 = a.opt("rate", 16_000);
    // Build the bank exactly like `lttool demo`.
    let mut songs = vec![];
    for d in crate::demos::DEMOS {
        let mut s = io::new_song();
        (d.build)(&mut s);
        songs.push(s);
    }
    let sfx = sfx_source();
    let specs: Vec<(usize, u8, u8)> = SFX.iter().enumerate().map(|(i, s)| (0, i as u8, s.priority)).collect();
    let refs: Vec<&Song> = songs.iter().map(|s| &**s).collect();
    let (bytes, _) = build_ltm1(&refs, &[&*sfx], &specs)?;
    let file = Ltm1::open(&bytes).map_err(|e| format!("{e:?}"))?;
    let bank: Box<HostBank> = Box::new(Bank::new(file).map_err(|e| format!("{e:?}"))?);
    let mut log = String::new();
    for sc in SCENARIOS {
        let mut g: Box<Game> = Box::new(GameAudio::new(rate, 8));
        let _ = writeln!(log, "## {} — {}\n", sc.file, sc.title);
        let mut out = Vec::new();
        let mut next = 0;
        let block = 128usize; // one Audio WRITE (512 bytes)
        let mut buf = vec![0i16; block * 2];
        let total = sc.seconds as usize * rate as usize;
        let mut frame = 0usize;
        let mut max_sfx = 0;
        let mut limited = 0u64;
        let mut ended_at = None;
        while frame < total {
            let now_ms = (frame as u64 * 1000 / rate as u64) as u32;
            while next < sc.script.len() && sc.script[next].0 <= now_ms {
                let what = match sc.script[next].1 {
                    Play(s, f) => format!("play_music({s}, fade {f} ms) -> {}", g.play_music(&bank, s, f)),
                    Crossfade(s, ms) => format!("crossfade({s}, {ms} ms) -> {}", if g.crossfade(&bank, s, ms) { "parallel" } else { "sequential" }),
                    Stop(ms) => {
                        g.stop_music(ms);
                        format!("stop_music({ms} ms)")
                    }
                    Fade(l, ms) => {
                        g.fade_music_to(l, ms);
                        format!("fade_music_to({l}, {ms} ms)")
                    }
                    Sfx(id, duck) => {
                        let before = g.active_sfx();
                        let h = g.play_sfx(&bank, id, duck);
                        format!(
                            "play_sfx({} \"{}\", duck {duck}) -> {} (active {} -> {})",
                            id,
                            SFX[id as usize].name,
                            if h.is_some() { "playing" } else { "rejected (lower priority than every slot)" },
                            before,
                            g.active_sfx()
                        )
                    }
                    Pause(p) => {
                        g.paused = p;
                        format!("paused = {p}")
                    }
                    Loop(l) => {
                        g.set_loop(l);
                        format!("set_loop({l})")
                    }
                };
                let _ = writeln!(log, "- {:6.3} s  {what}", now_ms as f64 / 1000.0);
                next += 1;
            }
            g.render(&bank, &bank, &mut buf);
            limited += g.engine.take_meters().limited as u64;
            max_sfx = max_sfx.max(g.active_sfx());
            out.extend_from_slice(&buf);
            frame += block;
            if ended_at.is_none() && next == sc.script.len() && !g.music_playing() && g.active_sfx() == 0 && g.engine.active_voices() == 0 && frame > rate as usize {
                ended_at = Some(frame);
                // Keep half a second of the tail, then stop.
                if sc.seconds > 30 {
                    break;
                }
            }
        }
        let an = crate::render::analyze(rate, &out, &[]);
        let _ = writeln!(log, "\nmax simultaneous SFX {max_sfx}, limiter frames {limited}");
        let _ = writeln!(log, "peak {:.2} dBFS, rms {:.2} dBFS, clipped {}, length {:.2} s", an.peak_dbfs, an.rms_dbfs, an.clipped_samples, an.seconds);
        if let Some(f) = ended_at {
            let _ = writeln!(log, "all audio ended at {:.2} s", f as f64 / rate as f64);
        }
        let _ = writeln!(log);
        io::write_wav(&dir.join(format!("{}.wav", sc.file)), rate, &out).map_err(|e| e.to_string())?;
    }
    std::fs::write(dir.join("GAME-DEMO-LOG.md"), &log).map_err(|e| e.to_string())?;
    print!("{log}");
    Ok(())
}
