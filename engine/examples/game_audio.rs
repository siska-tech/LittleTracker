//! Minimal game integration of `littletracker-engine` (host build).
//!
//!     cargo run --release -p littletracker-engine --example game_audio -- out.wav
//!
//! One LTM1 bank (`assets/songs/demo-bank.ltm1`, 5 songs + 9 effects) is
//! borrowed in place. The "game loop" below runs at 60 frames per second
//! and asks the engine for exactly the samples one frame needs, as a
//! LittleDOʳS game would in its STEP: title music, a few effects with
//! ducking, a crossfade into the boss theme, and a fade-out. Everything
//! the engine needs is a fixed-size value: no allocation, no threads.
//! On the device the `render` output goes to Audio 1.0 WRITE instead of a
//! file (see docs/GAME-AUDIO-SDK.md).
use littletracker_engine::format::ltm1::{Bank, Ltm1};
use littletracker_engine::game::GameAudio;
use std::io::Write;

const BANK: &[u8] = include_bytes!("../../assets/songs/demo-bank.ltm1");
const RATE: u32 = 16_000;
const FPS: u32 = 60;

// Song and effect numbers of the demo bank (`lttool info demo-bank.ltm1`).
const TITLE: u8 = 0; // Silicon Dawn
const BOSS: u8 = 2; // Iron Colossus
const JUMP: u8 = 0;
const COIN: u8 = 1;
const EXPLOSION: u8 = 3;
const ALARM: u8 = 8;

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "game_audio.wav".into());
    // Validate once; playback then reads the bytes without checks or copies.
    let file = Ltm1::open(BANK).expect("valid LTM1");
    // N = instrument capacity of the bank (42 in the demo bank).
    let bank: Box<Bank<'_, 64>> = Box::new(Bank::new(file).expect("bank fits"));
    // 12 voices: 8 for music, 4 effect slots.
    let mut audio: Box<GameAudio<12>> = Box::new(GameAudio::new(RATE, 8));

    let mut pcm = Vec::new();
    let mut frame = [0i16; (RATE / FPS) as usize * 2 + 2];
    for tick in 0..FPS * 40 {
        let t = tick as f32 / FPS as f32;
        // Game events, at fixed game times.
        match tick {
            0 => assert!(audio.play_music(&bank, TITLE, 500)),
            t if t == FPS * 3 => drop(audio.play_sfx(&bank, JUMP, 0)),
            t if t == FPS * 4 => drop(audio.play_sfx(&bank, COIN, 0)),
            // Explosion ducks the music (depth 100: to 69 %) while it plays.
            t if t == FPS * 6 => drop(audio.play_sfx(&bank, EXPLOSION, 100)),
            // Boss appears: alarm (highest priority, depth 160: to 51 %) and a
            // 2 s crossfade.
            t if t == FPS * 12 => {
                audio.play_sfx(&bank, ALARM, 160);
                audio.crossfade(&bank, BOSS, 2000);
            }
            t if t == FPS * 34 => audio.stop_music(4000),
            _ => {}
        }
        // Samples due in this game frame (keeps the rate exact over time).
        let due = ((tick + 1) as u64 * RATE as u64 / FPS as u64 - tick as u64 * RATE as u64 / FPS as u64) as usize;
        let buf = &mut frame[..due * 2];
        audio.render(&bank, &bank, buf);
        pcm.extend_from_slice(buf);
        if tick % (FPS * 5) == 0 {
            println!("{t:5.1}s  music {}  effects {}", audio.music_playing(), audio.active_sfx());
        }
    }
    let mut f = std::fs::File::create(&out).expect("create");
    let data = (pcm.len() * 2) as u32;
    let mut h = Vec::new();
    h.extend_from_slice(b"RIFF");
    h.extend_from_slice(&(36 + data).to_le_bytes());
    h.extend_from_slice(b"WAVEfmt ");
    h.extend_from_slice(&16u32.to_le_bytes());
    h.extend_from_slice(&[1, 0, 2, 0]);
    h.extend_from_slice(&RATE.to_le_bytes());
    h.extend_from_slice(&(RATE * 4).to_le_bytes());
    h.extend_from_slice(&[4, 0, 16, 0]);
    h.extend_from_slice(b"data");
    h.extend_from_slice(&data.to_le_bytes());
    f.write_all(&h).unwrap();
    for s in pcm {
        f.write_all(&s.to_le_bytes()).unwrap();
    }
    println!("wrote {out} ({:.1} s at {RATE} Hz)", 40.0);
}
