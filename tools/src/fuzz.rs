//! Mutation fuzzing of the LTRK decoder, the LTM1 reader and the MOD
//! importer. Inputs start from valid files (a demo song, the demo bank, a
//! synthetic module) and are damaged with deterministic xorshift
//! mutations: byte flips, overwrites with boundary values, truncation,
//! insertion, deletion and chunk-length damage. Every decode that succeeds
//! is also played for a short time. A panic aborts with the case number.
use crate::info::{build_ltm1, HostBank};
use crate::io;
use crate::Args;
use littletracker_engine::format::ltm1::{Bank, Ltm1};
use littletracker_engine::format::bytes::Crc32;
use littletracker_engine::format::modfile;
use std::sync::atomic::{AtomicU64, Ordering};

static CASE: AtomicU64 = AtomicU64::new(0);

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn mutate(base: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut d = base.to_vec();
    let count = 1 + rng.below(8);
    for _ in 0..count {
        if d.is_empty() {
            break;
        }
        let i = rng.below(d.len());
        match rng.below(8) {
            0 => d[i] ^= 1 << rng.below(8),
            1 => d[i] = [0, 1, 0x7f, 0x80, 0xfe, 0xff][rng.below(6)],
            2 => d[i] = rng.next() as u8,
            3 => d.truncate(i),
            4 => {
                let n = 1 + rng.below(16);
                let v = rng.next() as u8;
                d.splice(i..i, std::iter::repeat_n(v, n));
            }
            5 => {
                let n = (1 + rng.below(16)).min(d.len() - i);
                d.drain(i..i + n);
            }
            6 => {
                // Damage a 32-bit little-endian field (lengths, offsets).
                if i + 4 <= d.len() {
                    let v = [0u32, 1, 0xffff_ffff, 0x8000_0000, d.len() as u32, rng.next() as u32][rng.below(6)];
                    d[i..i + 4].copy_from_slice(&v.to_le_bytes());
                }
            }
            _ => {
                let j = rng.below(d.len());
                d.swap(i, j);
            }
        }
    }
    d
}

/// A tiny valid 4-channel module (synthetic; written here).
pub fn synthetic_mod() -> Vec<u8> {
    let mut m = vec![0u8; 1084];
    m[..6].copy_from_slice(b"fuzzme");
    for s in 0..3 {
        let o = 20 + s * 30;
        m[o + 22..o + 24].copy_from_slice(&(64u16 + s as u16 * 16).to_be_bytes());
        m[o + 25] = 40 + s as u8 * 8;
        m[o + 28..o + 30].copy_from_slice(&16u16.to_be_bytes());
    }
    m[950] = 3;
    m[952..955].copy_from_slice(&[0, 1, 0]);
    m[1080..1084].copy_from_slice(b"M.K.");
    for p in 0..2 {
        for row in 0..64 {
            for ch in 0..4 {
                let period: u16 = [428, 381, 339, 285][(row + ch + p) % 4];
                let sample = 1 + ((row / 4 + ch) % 3) as u8;
                let fx = [(0u8, 0u8), (0xC, 0x20), (0xA, 0x02), (0x4, 0x44), (0xE, 0x93), (0xD, 0x00)][(row + ch) % 6];
                if (row + ch) % 2 == 0 {
                    m.extend_from_slice(&[(sample & 0xf0) | (period >> 8) as u8, period as u8, (sample << 4) | fx.0, fx.1]);
                } else {
                    m.extend_from_slice(&[0, 0, fx.0, fx.1]);
                }
            }
        }
    }
    for s in 0..3 {
        for i in 0..(64 + s * 16) * 2 {
            m.push(((i * 37 + s * 11) % 251) as u8);
        }
    }
    m
}

/// Repair the checksums so mutations reach the structural checks.
fn fix_ltrk(d: &mut [u8]) {
    let n = d.len();
    if n >= 12 && &d[n - 12..n - 8] == b"END " {
        let crc = Crc32::of(&d[..n - 12]);
        d[n - 4..].copy_from_slice(&crc.to_le_bytes());
    }
}

fn fix_ltm1(d: &mut [u8]) {
    if d.len() >= 16 {
        let n = d.len() as u32;
        d[8..12].copy_from_slice(&n.to_le_bytes());
        let crc = Crc32::of(&d[16..]);
        d[12..16].copy_from_slice(&crc.to_le_bytes());
    }
}

fn play_briefly(view: &dyn littletracker_engine::SongView) {
    let mut p = Box::new(crate::render::HostPlayer::new(16_000));
    p.play(view, 0, 0);
    let mut buf = [0i16; 512];
    for _ in 0..6 {
        p.render(view, &mut buf);
    }
}

pub fn cmd_fuzz(a: &Args) -> Result<(), String> {
    let cases: u64 = a.opt("cases", 12_000);
    let seed: u64 = a.opt("seed", 0x5eed_1e77);
    std::panic::set_hook(Box::new(|info| {
        eprintln!("PANIC in fuzz case {}: {info}", CASE.load(Ordering::Relaxed));
    }));
    let mut song = io::new_song();
    (crate::demos::DEMOS[0].build)(&mut song);
    let ltrk = io::ltrk_bytes(&song);
    let sfx = crate::game_demo::sfx_source();
    let specs: Vec<(usize, u8, u8)> = crate::game_demo::SFX.iter().enumerate().map(|(i, s)| (0, i as u8, s.priority)).collect();
    let (ltm1, _) = build_ltm1(&[&song], &[&*sfx], &specs)?;
    let module = synthetic_mod();
    // The seeds themselves must be accepted.
    io::validate_ltrk(&ltrk).map_err(|e| format!("seed LTRK {e:?}"))?;
    Ltm1::open(&ltm1).map_err(|e| format!("seed LTM1 {e:?}"))?;
    modfile::import(&module, &mut io::new_song()).map_err(|e| format!("seed MOD {e:?}"))?;

    let mut rng = Rng(seed | 1);
    let mut stats = [[0u64; 2]; 3];
    let mut target = io::new_song();
    for case in 0..cases {
        CASE.store(case, Ordering::Relaxed);
        match case % 3 {
            0 => {
                let mut d = mutate(&ltrk, &mut rng);
                if case % 9 != 0 {
                    fix_ltrk(&mut d);
                }
                let ok_validate = io::validate_ltrk(&d).is_ok();
                let ok_load = io::decode_ltrk(&d, &mut target).is_ok();
                if ok_validate != ok_load {
                    return Err(format!("case {case}: validate-only and load disagree"));
                }
                if ok_load {
                    play_briefly(&*target);
                    // A file that decodes must re-encode and decode again.
                    let again = io::ltrk_bytes(&target);
                    io::validate_ltrk(&again).map_err(|e| format!("case {case}: re-encoded file rejected {e:?}"))?;
                }
                stats[0][ok_load as usize] += 1;
            }
            1 => {
                let mut d = mutate(&ltm1, &mut rng);
                if case % 9 != 1 {
                    fix_ltm1(&mut d);
                }
                let ok = match Ltm1::open(&d) {
                    Ok(f) => match Bank::<255>::new(f) {
                        Ok(bank) => {
                            let bank: Box<HostBank> = Box::new(bank);
                            for s in 0..bank.file.songs() {
                                if let Some(v) = bank.song(s) {
                                    play_briefly(&v);
                                }
                            }
                            for s in 0..bank.file.sfx_count() {
                                if let Some(v) = bank.sfx(s) {
                                    play_briefly(&v);
                                }
                            }
                            true
                        }
                        Err(_) => false,
                    },
                    Err(_) => false,
                };
                stats[1][ok as usize] += 1;
            }
            _ => {
                let d = mutate(&module, &mut rng);
                let ok = modfile::import(&d, &mut target).is_ok();
                if ok {
                    play_briefly(&*target);
                }
                stats[2][ok as usize] += 1;
            }
        }
    }
    println!("fuzz cases     {cases} (seed {seed:#x})");
    for (name, s) in ["LTRK", "LTM1", "MOD "].iter().zip(stats) {
        println!("{name}  rejected {:>6}  accepted {:>6}", s[0], s[1]);
    }
    println!("panics         0");
    Ok(())
}
