//! Host simulation of the Studio: drives the same `littletracker-studio`
//! code the XAP runs (keys, audio blocks, band painting, jobs) to produce
//! screenshots and a demo video. Everything here is a HOST SIMULATION;
//! nothing is measured on hardware.
use crate::io::{decode_ltrk, ltrk_bytes, new_song, write_wav};
use crate::Args;
use littletracker_engine::song::Song;
use littletracker_studio::app::{FileEntry, Job, JobResult, Screen, MAX_FILES};
use littletracker_studio::i18n::Lang;
use littletracker_studio::{Band, Face, Key, KeyEvent, Studio, H, W};
use std::path::{Path, PathBuf};

pub const BAND_ROWS: usize = 16;
pub const SIM_RATE: u32 = 16_000;
const BLOCK: usize = 128;

/// Locate the OFL LDF1 face shipped for host tools and tests (host only; the
/// device maps /assets/face.ldf).
pub fn face_bytes() -> Result<Vec<u8>, String> {
    if let Ok(env_path) = std::env::var("LITTLEDORS_FACE_LDF") {
        let p = PathBuf::from(env_path);
        return std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()));
    }
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    for rel in ["../assets/mixed.ldf", "../../sdk/template/assets/phase9/mixed.ldf"] {
        let p = here.join(rel);
        if p.is_file() {
            return std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()));
        }
    }
    let p = here.join("../assets/mixed.ldf");
    std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))
}

pub struct Sim {
    pub studio: Box<Studio>,
    pub song: Box<Song>,
    pub now: u32,
    pub audio: Vec<i16>,
    pub keep_audio: bool,
    store: PathBuf,
    songs_dir: PathBuf,
    frac: u32,
}

impl Sim {
    pub fn new(store: &Path) -> Self {
        let mut studio: Box<Studio> = Box::new(Studio::new(SIM_RATE));
        let mut song = new_song();
        studio.new_song(&mut song);
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        Self {
            studio,
            song,
            now: 1000,
            audio: Vec::new(),
            keep_audio: false,
            store: store.to_path_buf(),
            songs_dir: here.join("../assets/songs"),
            frac: 0,
        }
    }

    pub fn load(&mut self, path: &Path) -> Result<(), String> {
        let data = std::fs::read(path).map_err(|e| e.to_string())?;
        decode_ltrk(&data, &mut self.song).map_err(|e| format!("{e:?}"))?;
        Ok(())
    }

    pub fn key(&mut self, ev: KeyEvent) {
        self.studio.key(&mut self.song, ev);
        self.jobs();
    }

    pub fn press(&mut self, k: Key) {
        self.key(KeyEvent::press(k));
        self.key(KeyEvent::release(k));
    }

    pub fn ch(&mut self, c: char) {
        self.press(Key::Char(c));
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn ctrl(&mut self, c: char) {
        self.key(KeyEvent::ctrl(Key::Char(c)));
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn typ(&mut self, s: &str) {
        for c in s.chars() {
            self.ch(c);
        }
    }

    /// Advance `ms` of time: audio in 128-frame blocks, studio ticks.
    pub fn run(&mut self, ms: u32) {
        let frames_total = (ms as u64 * SIM_RATE as u64 + self.frac as u64) / 1000;
        self.frac = ((ms as u64 * SIM_RATE as u64 + self.frac as u64) % 1000) as u32;
        let mut left = frames_total as usize;
        let mut buf = [0i16; BLOCK * 2];
        while left > 0 {
            let n = left.min(BLOCK);
            self.studio.render(&self.song, &mut buf[..n * 2]);
            if self.keep_audio {
                self.audio.extend_from_slice(&buf[..n * 2]);
            }
            left -= n;
            self.now += (n as u32 * 1000) / SIM_RATE;
            self.studio.tick(&self.song, self.now);
        }
        self.studio.tick(&self.song, self.now);
        self.jobs();
    }

    /// Paint the whole screen in bands, like the device does.
    pub fn frame(&self, face: &Face<'_>) -> Vec<u16> {
        let mut px = vec![0u16; (W * H) as usize];
        for (i, chunk) in px.chunks_mut(W as usize * BAND_ROWS).enumerate() {
            let mut band = Band::new((i * BAND_ROWS) as i32, chunk);
            self.studio.paint(&self.song, face, &mut band);
        }
        px
    }

    /// Execute platform jobs against the host file system.
    fn jobs(&mut self) {
        while let Some(job) = self.studio.job.take() {
            let r = self.run_job(job);
            self.studio.job_done(&self.song, job, r);
        }
    }

    fn run_job(&mut self, job: Job) -> JobResult {
        use littletracker_studio::i18n::S;
        let name = |n: &[u8; 12], len: u8, ext: &str| format!("{}.{ext}", String::from_utf8_lossy(&n[..len as usize]));
        match job {
            Job::List => {
                let mut list: Vec<FileEntry> = Vec::new();
                for (dir, sd) in [(&self.store, false), (&self.songs_dir, true)] {
                    let Ok(rd) = std::fs::read_dir(dir) else { continue };
                    let mut names: Vec<_> = rd.flatten().collect();
                    names.sort_by_key(|e| e.file_name());
                    for e in names {
                        let n = e.file_name().to_string_lossy().to_uppercase();
                        if !(n.ends_with(".LTR") || n.ends_with(".LTRK")) || list.len() >= MAX_FILES {
                            continue;
                        }
                        let mut f = FileEntry::EMPTY;
                        let b = n.as_bytes();
                        let l = b.len().min(24);
                        f.name[..l].copy_from_slice(&b[..l]);
                        f.len = l as u8;
                        f.size = e.metadata().map(|m| m.len() as u32).unwrap_or(0);
                        f.sd = sd;
                        list.push(f);
                    }
                }
                self.studio.file_count = list.len() as u8;
                for (i, f) in list.iter().enumerate() {
                    self.studio.files[i] = *f;
                }
                self.studio.file_sel = self.studio.file_sel.min(self.studio.file_count.saturating_sub(1));
                JobResult::Done
            }
            Job::Load { index } => {
                let f = self.studio.files[index as usize];
                let dir = if f.sd { &self.songs_dir } else { &self.store };
                let path = std::fs::read_dir(dir)
                    .ok()
                    .and_then(|rd| rd.flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(f.name())))
                    .map(|e| e.path());
                let Some(path) = path else { return JobResult::Failed(S::Failed) };
                let Ok(data) = std::fs::read(&path) else { return JobResult::Failed(S::Failed) };
                // Decode into a scratch song first: a bad file leaves the
                // current one untouched.
                let mut tmp = new_song();
                if decode_ltrk(&data, &mut tmp).is_err() {
                    return JobResult::Failed(S::BadFile);
                }
                self.song = tmp;
                JobResult::Done
            }
            Job::Save { name: n, len } => {
                let _ = std::fs::create_dir_all(&self.store);
                let path = self.store.join(name(&n, len, "LTR"));
                let tmp = path.with_extension("TMP");
                let bytes = ltrk_bytes(&self.song);
                if std::fs::write(&tmp, &bytes).and_then(|_| std::fs::rename(&tmp, &path)).is_err() {
                    return JobResult::Failed(S::Failed);
                }
                JobResult::Done
            }
            Job::ExportLtm1 { name: n, len } => {
                let path = self.store.join(name(&n, len, "LTM"));
                match crate::info::build_ltm1(&[&*self.song], &[], &[]) {
                    Ok((bytes, _)) if std::fs::write(&path, &bytes).is_ok() => JobResult::Done,
                    _ => JobResult::Failed(S::Failed),
                }
            }
            Job::ExportWav { name: n, len } => {
                let path = self.store.join(name(&n, len, "WAV"));
                let opts = crate::render::Options { max_seconds: 30, ..crate::render::Options::default() };
                let r = crate::render::render(&*self.song, &opts);
                match write_wav(&path, opts.rate, &r.samples) {
                    Ok(()) => JobResult::Done,
                    Err(_) => JobResult::Failed(S::Failed),
                }
            }
        }
    }
}

// ---------------------------------------------------------------- PNG

fn crc32(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
}

/// RGB565 frame -> PNG (uncompressed deflate; no dependencies).
pub fn png(px: &[u16], w: usize, h: usize, scale: usize) -> Vec<u8> {
    let (sw, sh) = (w * scale, h * scale);
    let mut raw = Vec::with_capacity((sw * 3 + 1) * sh);
    for y in 0..sh {
        raw.push(0);
        for x in 0..sw {
            let p = px[(y / scale) * w + x / scale];
            let r = ((p >> 11) & 31) as u8;
            let g = ((p >> 5) & 63) as u8;
            let b = (p & 31) as u8;
            raw.extend_from_slice(&[(r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2)]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let mut a = (1u32, 0u32);
    for &b in &raw {
        a.0 = (a.0 + b as u32) % 65521;
        a.1 = (a.1 + a.0) % 65521;
    }
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, blk) in blocks.iter().enumerate() {
        z.push((i + 1 == blocks.len()) as u8);
        let n = blk.len() as u16;
        z.extend_from_slice(&n.to_le_bytes());
        z.extend_from_slice(&(!n).to_le_bytes());
        z.extend_from_slice(blk);
    }
    z.extend_from_slice(&((a.1 << 16) | a.0).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(sw as u32).to_be_bytes());
    ihdr.extend_from_slice(&(sh as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

// ---------------------------------------------------------------- scenes

fn goto(sim: &mut Sim, s: Screen) {
    let n = Screen::ALL.iter().position(|x| *x == s).unwrap() as u8 + 1;
    sim.press(Key::F(n));
}

fn set_lang(sim: &mut Sim, lang: Lang, dark: bool) {
    sim.studio.settings.lang = lang;
    sim.studio.settings.dark = dark;
}

/// Song loaded, playing for a while, cursor following: the base state.
fn playing_state(store: &Path, song: &str, ms: u32) -> Result<Sim, String> {
    let mut sim = Sim::new(store);
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    sim.load(&here.join("../assets/songs").join(song))?;
    sim.press(Key::Enter);
    sim.run(ms);
    Ok(sim)
}

pub fn cmd_screens(args: &Args) -> Result<(), String> {
    let out = PathBuf::from(args.pos.first().ok_or("usage: lttool screens <out-dir>")?);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let scale: usize = args.opt("scale", 2);
    let face_data = face_bytes()?;
    let face = Face::open(&face_data).ok_or("bad LDF1 face")?;
    let store = out.join("store");
    let mut shots: Vec<(String, Vec<u16>)> = Vec::new();
    let langs = [(Lang::En, "en"), (Lang::Ja, "ja"), (Lang::Vi, "vi")];

    for &(lang, code) in &langs {
        for dark in [true, false] {
            let theme = if dark { "dark" } else { "light" };
            let tag = |s: &str| format!("{s}-{code}-{theme}");
            // Pattern editor while playing.
            let mut sim = playing_state(&store, "silicon-dawn.ltrk", 21_000)?;
            set_lang(&mut sim, lang, dark);
            sim.run(40);
            shots.push((tag("pattern"), sim.frame(&face)));
            if lang == Lang::En && dark {
                // Compact 8-channel and detailed 2-channel views.
                for (v, name) in [(1u8, "pattern8"), (2, "pattern2")] {
                    sim.studio.settings.view = [
                        littletracker_studio::app::PatternView::Four,
                        littletracker_studio::app::PatternView::Eight,
                        littletracker_studio::app::PatternView::Two,
                    ][v as usize];
                    sim.run(40);
                    shots.push((tag(name), sim.frame(&face)));
                }
                sim.studio.settings.view = littletracker_studio::app::PatternView::Four;
            }
            // Mixer with each visualization.
            goto(&mut sim, Screen::Mixer);
            let modes: &[(u8, &str)] = if lang == Lang::En && dark {
                &[(0, "mixer-scope"), (2, "mixer-spectrum16"), (3, "mixer-spectrum32"), (1, "mixer-spectrum8"), (4, "mixer-piano")]
            } else {
                &[(2, "mixer-spectrum16")]
            };
            for &(m, name) in modes {
                sim.studio.vis_mode = m;
                sim.run(300);
                shots.push((tag(name), sim.frame(&face)));
            }
            // Song screen.
            goto(&mut sim, Screen::Song);
            sim.run(20);
            shots.push((tag("song"), sim.frame(&face)));
            sim.press(Key::Enter); // stop
            // Instrument designer: an FM instrument with the envelope.
            goto(&mut sim, Screen::Instrument);
            sim.studio.inst = 3;
            sim.studio.inst_field = 6;
            sim.run(20);
            shots.push((tag("instrument"), sim.frame(&face)));
            if lang == Lang::En && dark {
                // Macro editor.
                let n = 40;
                for _ in 0..n {
                    sim.press(Key::Down);
                }
                sim.studio.macro_kind = 1;
                sim.run(20);
                shots.push((tag("instrument-macro"), sim.frame(&face)));
            }
            // Waves.
            goto(&mut sim, Screen::Wave);
            sim.studio.wave_sel = 2;
            sim.run(20);
            shots.push((tag("wave"), sim.frame(&face)));
            // Files.
            goto(&mut sim, Screen::File);
            sim.run(20);
            shots.push((tag("file"), sim.frame(&face)));
            // Settings and help.
            goto(&mut sim, Screen::Settings);
            sim.run(20);
            shots.push((tag("settings"), sim.frame(&face)));
            goto(&mut sim, Screen::Help);
            sim.run(20);
            shots.push((tag("help"), sim.frame(&face)));
        }
    }
    // An editing session: selection and edit mode on a fresh song.
    {
        let mut sim = Sim::new(&store);
        sim.ch(' ');
        for c in "q.e.t.e.".chars() {
            if c == '.' {
                sim.press(Key::Down);
            } else {
                sim.ch(c);
            }
        }
        sim.press(Key::Home);
        for _ in 0..6 {
            sim.key(KeyEvent::shift(Key::Down));
        }
        sim.run(200);
        shots.push(("editing-en-dark".into(), sim.frame(&face)));
    }
    let mut index = String::from("# LittleTracker screenshots (host simulation)\n\nGenerated by `lttool screens`; the same studio code as the XAP, painted in 16-row bands.\n\n");
    for (name, px) in &shots {
        let file = format!("{name}.png");
        std::fs::write(out.join(&file), png(px, W as usize, H as usize, scale)).map_err(|e| e.to_string())?;
        index.push_str(&format!("- [{name}]({file})\n"));
    }
    std::fs::write(out.join("INDEX.md"), index).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&store);
    println!("{} screenshots -> {}", shots.len(), out.display());
    Ok(())
}

// ---------------------------------------------------------------- video

/// A scripted tour (~80 s) rendered to raw frames + WAV, muxed by ffmpeg.
pub fn cmd_video(args: &Args) -> Result<(), String> {
    let out = PathBuf::from(args.pos.first().ok_or("usage: lttool video <out.mp4>")?);
    let fps: u32 = args.opt("fps", 30);
    let face_data = face_bytes()?;
    let face = Face::open(&face_data).ok_or("bad LDF1 face")?;
    let work = out.with_extension("work");
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let mut sim = Sim::new(&work.join("store"));
    sim.keep_audio = true;
    let mut frames: Vec<u8> = Vec::new();
    let mut count = 0u32;
    let frame_ms = 1000 / fps;
    let shoot = |sim: &mut Sim, ms: u32, frames: &mut Vec<u8>, count: &mut u32| {
        let n = (ms / frame_ms).max(1);
        for _ in 0..n {
            sim.run(frame_ms);
            for p in sim.frame(&face) {
                frames.extend_from_slice(&p.to_le_bytes());
            }
            *count += 1;
        }
    };
    // 1. Write a phrase into a fresh song (edit mode, note entry).
    sim.studio.settings.octave = 4;
    shoot(&mut sim, 1500, &mut frames, &mut count);
    sim.ch(' ');
    for c in "q.e.t.e.u.t.e.t.".chars() {
        if c == '.' {
            sim.press(Key::Down);
        } else {
            sim.key(KeyEvent::press(Key::Char(c)));
            shoot(&mut sim, 130, &mut frames, &mut count);
            sim.key(KeyEvent::release(Key::Char(c)));
        }
        shoot(&mut sim, 70, &mut frames, &mut count);
    }
    sim.ch(' ');
    sim.press(Key::Home);
    sim.press(Key::Enter);
    shoot(&mut sim, 3500, &mut frames, &mut count);
    sim.press(Key::Enter);
    // 2. Open a demo song from the file screen.
    sim.press(Key::F(6));
    shoot(&mut sim, 1200, &mut frames, &mut count);
    let target = (0..sim.studio.file_count).find(|&i| sim.studio.files[i as usize].name().starts_with("SILICON"));
    for _ in 0..target.unwrap_or(0) {
        sim.press(Key::Down);
        shoot(&mut sim, 150, &mut frames, &mut count);
    }
    sim.press(Key::Enter);
    sim.press(Key::Enter); // second press: discard the unsaved phrase
    shoot(&mut sim, 800, &mut frames, &mut count);
    // 3. Play: pattern view, then mixer visualizations.
    sim.press(Key::Enter);
    shoot(&mut sim, 14_000, &mut frames, &mut count);
    sim.press(Key::F(5));
    for m in [0u8, 2, 3, 4] {
        sim.studio.vis_mode = m;
        shoot(&mut sim, 5_000, &mut frames, &mut count);
    }
    // 4. Song order and instruments while it plays.
    sim.press(Key::F(2));
    shoot(&mut sim, 5_000, &mut frames, &mut count);
    sim.press(Key::F(3));
    for _ in 0..4 {
        sim.press(Key::Tab);
        shoot(&mut sim, 1_200, &mut frames, &mut count);
    }
    // 5. Languages and themes on the pattern screen.
    sim.press(Key::F(1));
    for (lang, dark) in [(Lang::Ja, true), (Lang::Vi, false), (Lang::En, true)] {
        sim.studio.settings.lang = lang;
        sim.studio.settings.dark = dark;
        shoot(&mut sim, 4_000, &mut frames, &mut count);
    }
    // 6. A different song, then a fade to the end.
    sim.press(Key::Enter);
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    sim.load(&here.join("../assets/songs/crystal-cavern.ltrk"))?;
    sim.press(Key::Enter);
    shoot(&mut sim, 12_000, &mut frames, &mut count);
    sim.press(Key::F(5));
    sim.studio.vis_mode = 4;
    shoot(&mut sim, 8_000, &mut frames, &mut count);
    sim.press(Key::Enter);
    shoot(&mut sim, 1_500, &mut frames, &mut count);

    let raw = work.join("frames.rgb565");
    let wav = work.join("audio.wav");
    std::fs::write(&raw, &frames).map_err(|e| e.to_string())?;
    write_wav(&wav, SIM_RATE, &sim.audio).map_err(|e| e.to_string())?;
    let status = std::process::Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pixel_format", "rgb565le", "-video_size", "320x320"])
        .args(["-framerate", &fps.to_string()])
        .arg("-i")
        .arg(&raw)
        .arg("-i")
        .arg(&wav)
        .args(["-vf", "scale=640:640:flags=neighbor", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18"])
        .args(["-c:a", "aac", "-b:a", "160k", "-shortest"])
        .args(["-metadata", "comment=LittleTracker host simulation (not hardware capture)"])
        .arg(&out)
        .status()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    if !status.success() {
        return Err("ffmpeg failed".into());
    }
    let _ = std::fs::remove_dir_all(&work);
    println!("{} frames ({:.1} s at {fps} fps) -> {}", count, count as f32 / fps as f32, out.display());
    Ok(())
}
