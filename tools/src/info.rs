//! info / validate / convert / import-mod / presets / bench / demo writing.
use crate::io::{self, Kind, VecSink};
use crate::render::{self, Options, Rendered};
use crate::Args;
use littletracker_engine::format::ltm1::{self, Bank, Builder, Ltm1};
use littletracker_engine::format::modfile;
use littletracker_engine::song::{NO_LOOP, NO_PATTERN};
use littletracker_engine::{presets, Instrument, Kind as IKind, Song};
use std::fmt::Write as _;
use std::path::Path;

pub type HostBank<'a> = Bank<'a, 255>;

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

/// Render an LTRK, MOD or `bank.ltm1[:index]`.
pub fn render_any(input: &str, opt: &Options) -> Result<Rendered, String> {
    let (path, index) = match input.rsplit_once(':') {
        Some((p, i)) if i.chars().all(|c| c.is_ascii_digit()) && p.len() > 1 => (p, i.parse::<u8>().unwrap_or(0)),
        _ => (input, 0),
    };
    let data = read(path)?;
    match io::sniff(&data) {
        Kind::Ltm1 => {
            let file = Ltm1::open(&data).map_err(|e| format!("{e:?}"))?;
            let bank: Box<HostBank> = Box::new(Bank::new(file).map_err(|e| format!("{e:?}"))?);
            let song = bank.song(index).ok_or("no such song in bank")?;
            Ok(render::render(&song, opt))
        }
        _ => {
            let song = io::load_song(Path::new(path))?;
            Ok(render::render(&*song, opt))
        }
    }
}

fn kind_name(i: &Instrument) -> &'static str {
    match i.kind {
        IKind::Psg => match i.wave {
            0 => "PSG pulse",
            1 => "PSG triangle",
            2 => "PSG saw",
            3 => "PSG sine",
            4 => "PSG noise",
            _ => "PSG short noise",
        },
        IKind::Wavetable => "wavetable",
        IKind::Fm => "2-op FM",
        IKind::Sample => "sample",
    }
}

fn name16(n: &[u8; 16]) -> String {
    let end = n.iter().position(|&b| b == 0).unwrap_or(16);
    String::from_utf8_lossy(&n[..end]).into_owned()
}

/// Human-readable description of an editable song.
pub fn describe(song: &Song) -> String {
    let mut o = String::new();
    let i = song.info;
    let _ = writeln!(o, "title         {}", song.title());
    let _ = writeln!(o, "author        {}", song.author());
    let _ = writeln!(o, "channels      {}", i.channels);
    let _ = writeln!(o, "rows/pattern  {}", i.rows);
    let _ = writeln!(o, "speed / bpm   {} / {}", i.speed, i.bpm);
    let _ = writeln!(o, "orders        {}", i.order_len);
    let _ = writeln!(
        o,
        "loop          {}",
        if i.loop_order == NO_LOOP { "none (song ends)".to_string() } else { format!("to order {:02X}", i.loop_order) }
    );
    let _ = writeln!(o, "patterns      {} used of {} slots ({} of {} pool cells)", song.used_patterns(), song.pool_slots(), song.used_patterns() * i.rows as usize, littletracker_engine::song::POOL_CELLS);
    let _ = writeln!(o, "samples       {} ({} bytes)", song.sample_count(), song.bank_used);
    let _ = writeln!(o, "\ninstruments:");
    for (k, inst) in song.instruments.iter().enumerate() {
        if *inst == Instrument::EMPTY {
            continue;
        }
        let _ = writeln!(o, "  {:02X} {:<16} {:<15} vol {:2}  adsr {:3} {:3} {:3} {:3}", k + 1, name16(&inst.name), kind_name(inst), inst.volume, inst.adsr.attack, inst.adsr.decay, inst.adsr.sustain, inst.adsr.release);
    }
    let _ = writeln!(o, "\norder list (pattern id per channel, -- = empty):");
    for pos in 0..i.order_len as usize {
        let _ = write!(o, "  {:02X}:", pos);
        for c in 0..i.channels as usize {
            let p = song.orders[pos][c];
            if p == NO_PATTERN {
                let _ = write!(o, " --");
            } else {
                let _ = write!(o, " {:02X}", p);
            }
        }
        let _ = writeln!(o);
    }
    o
}

pub fn cmd_info(a: &Args) -> Result<(), String> {
    let [path] = &a.pos[..] else { return Err("info <file>".into()) };
    let data = read(path)?;
    match io::sniff(&data) {
        Kind::Ltm1 => {
            let f = Ltm1::open(&data).map_err(|e| format!("{e:?}"))?;
            println!("LTM1 bank, {} bytes", data.len());
            println!("songs {}  sfx {}  instruments {}", f.songs(), f.sfx_count(), f.instruments());
            for s in 0..f.songs() {
                println!("  song {s}: {}", f.title(s));
            }
            for s in 0..f.sfx_count() {
                let x = f.sfx(s).map_err(|e| format!("{e:?}"))?;
                println!("  sfx {s}: rows {} speed {} bpm {} priority {}", x.rows, x.speed, x.bpm, x.priority);
            }
        }
        Kind::Ltrk | Kind::Mod => {
            let song = io::load_song(Path::new(path))?;
            print!("{}", describe(&song));
        }
        Kind::Wav => {
            let (rate, ch, s) = io::read_wav(&data)?;
            println!("WAV {rate} Hz, {ch} channels, {:.2} s", s.len() as f64 / ch.max(1) as f64 / rate as f64);
        }
        Kind::Unknown => return Err("unknown file type".into()),
    }
    Ok(())
}

pub fn cmd_validate(a: &Args) -> Result<(), String> {
    if a.pos.is_empty() {
        return Err("validate <file>...".into());
    }
    let mut bad = 0;
    for path in &a.pos {
        let data = read(path)?;
        let r = match io::sniff(&data) {
            Kind::Ltrk => io::validate_ltrk(&data).map_err(|e| format!("{e:?}")),
            Kind::Ltm1 => Ltm1::open(&data).and_then(|f| Bank::<255>::new(f).map(|_| ())).map_err(|e| format!("{e:?}")),
            Kind::Mod => modfile::import(&data, &mut io::new_song()).map(|_| ()).map_err(|e| format!("{e:?}")),
            Kind::Wav => io::read_wav(&data).map(|_| ()),
            Kind::Unknown => Err("unknown file type".into()),
        };
        match r {
            Ok(()) => println!("OK    {path}"),
            Err(e) => {
                bad += 1;
                println!("FAIL  {path}: {e}");
            }
        }
    }
    if bad == 0 { Ok(()) } else { Err(format!("{bad} file(s) failed")) }
}

/// Build an LTM1 from songs (+ sfx specs `(source index, pattern, priority)`).
pub fn build_ltm1(songs: &[&Song], sfx_sources: &[&Song], sfx: &[(usize, u8, u8)]) -> Result<(Vec<u8>, ltm1::Stats), String> {
    let mut b = Box::new(Builder::new());
    for s in songs {
        b.add_song(s).map_err(|e| format!("{e:?}"))?;
    }
    let mut src_ids = vec![];
    for s in sfx_sources {
        src_ids.push(b.add_sfx_source(s).map_err(|e| format!("{e:?}"))?);
    }
    for &(src, pat, prio) in sfx {
        b.add_sfx(src_ids[src], pat, prio).map_err(|e| format!("{e:?}"))?;
    }
    b.prepare().map_err(|e| format!("{e:?}"))?;
    let mut sink = VecSink(Vec::new());
    let stats = b.write(&mut sink).map_err(|e| format!("{e:?}"))?;
    Ok((sink.0, stats))
}

pub fn cmd_convert(a: &Args) -> Result<(), String> {
    let Some((out, inputs)) = a.pos.split_first() else { return Err("convert <out.ltm1> <song.ltrk>...".into()) };
    let mut songs = vec![];
    for p in inputs {
        songs.push(io::load_song(Path::new(p))?);
    }
    let mut srcs = vec![];
    let mut sfx = vec![];
    for spec in a.all("sfx") {
        let parts: Vec<&str> = spec.split(':').collect();
        let [path, pat, prio] = parts[..] else { return Err(format!("bad --sfx {spec}")) };
        let pat = u8::from_str_radix(pat, 16).map_err(|_| "pattern id is hex")?;
        let prio: u8 = prio.parse().map_err(|_| "priority 0..255")?;
        srcs.push(io::load_song(Path::new(path))?);
        sfx.push((srcs.len() - 1, pat, prio));
    }
    let refs: Vec<&Song> = songs.iter().map(|s| &**s).collect();
    let srefs: Vec<&Song> = srcs.iter().map(|s| &**s).collect();
    let (bytes, st) = build_ltm1(&refs, &srefs, &sfx)?;
    std::fs::write(out, &bytes).map_err(|e| e.to_string())?;
    println!("wrote {out}: {} bytes, {} instruments, {} waves, {} samples, {} patterns", bytes.len(), st.instruments, st.waves, st.samples, st.patterns);
    if st.wave_warnings > 0 {
        println!("warning: {} Wxx effects refer to wave numbers that were renumbered", st.wave_warnings);
    }
    Ok(())
}

pub fn cmd_import_mod(a: &Args) -> Result<(), String> {
    let [inp, out] = &a.pos[..] else { return Err("import-mod <in.mod> <out.ltrk>".into()) };
    let data = read(inp)?;
    let mut song = io::new_song();
    let rep = modfile::import(&data, &mut song).map_err(|e| format!("{e:?}"))?;
    std::fs::write(out, io::ltrk_bytes(&song)).map_err(|e| e.to_string())?;
    println!("{rep:#?}");
    Ok(())
}

/// The preset bank as a song (one demo phrase per preset) + previews.
pub fn preset_song(song: &mut Song, only: Option<usize>) {
    use crate::dsl::Writer;
    let info = littletracker_engine::Info { channels: 1, rows: 32, speed: 6, bpm: 125, ..littletracker_engine::Info::DEFAULT };
    let mut w = Writer::new(song, "LittleTracker Presets", "LittleTracker", info);
    for k in 0..presets::COUNT {
        w.instrument(k, presets::preset(k));
    }
    let range = match only {
        Some(k) => k..k + 1,
        None => 0..presets::COUNT,
    };
    for k in range {
        let name = presets::NAMES[k];
        let phrase = match name {
            "Kick" | "Snare" | "Hi-hat" | "Tom" => "/4 C2 . C2 C2 . C2 . C2",
            "Laser" | "Coin" | "Explosion" => "/8 C5 . G5 . ",
            "Bass" | "FM Bass" => "/2 C2 . C2 G2 . C3 . A#2 G2 . F2 . G2 . = .",
            "Noise" => "/8 C5 . = .",
            _ => "/2 C4 . E4 . G4 . C5 . . . G4 . E4 . = .",
        };
        let phrase = match name {
            "Kick" => "/4 C2 . C2 C2 . C2 . C2",
            "Snare" => "/4 D3 . D3 D3 . D3 . D3",
            "Hi-hat" => "/2 C5 C5 C5 C5 C5 C5 C5 C5 C5 C5 C5 C5 C5 C5 C5 C5",
            _ => phrase,
        };
        let id = w.text(phrase, k as u8);
        w.order(&[id]);
    }
    w.loop_to(NO_LOOP);
}

pub fn cmd_presets(a: &Args) -> Result<(), String> {
    let [dir] = &a.pos[..] else { return Err("presets <out-dir>".into()) };
    let dir = Path::new(dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut song = io::new_song();
    preset_song(&mut song, None);
    std::fs::write(dir.join("presets.ltrk"), io::ltrk_bytes(&song)).map_err(|e| e.to_string())?;
    let mut opt = crate::render_options(a);
    opt.tail_ms = 800;
    let mut table = String::from("| # | Preset | Kind | Peak dBFS | RMS dBFS |\n|---|---|---|---|---|\n");
    for k in 0..presets::COUNT {
        let mut one = io::new_song();
        preset_song(&mut one, Some(k));
        let r = render::render(&*one, &opt);
        let an = render::analyze(opt.rate, &r.samples, &[]);
        let file = format!("{:02}-{}.wav", k + 1, presets::NAMES[k].to_lowercase().replace([' ', '.'], "-").replace("--", "-"));
        crate::io::write_wav(&dir.join(&file), opt.rate, &r.samples).map_err(|e| e.to_string())?;
        let _ = writeln!(table, "| {:02} | {} | {} | {:.1} | {:.1} |", k + 1, presets::NAMES[k], kind_name(&presets::preset(k)), an.peak_dbfs, an.rms_dbfs);
        if an.clipped_samples > 0 {
            return Err(format!("preset {} clips", presets::NAMES[k]));
        }
    }
    std::fs::write(dir.join("presets.md"), &table).map_err(|e| e.to_string())?;
    print!("{table}");
    Ok(())
}

/// Host-side speed of the engine (not a device number): whole-song
/// throughput, then per-block timing in the device's block size.
pub fn cmd_bench(a: &Args) -> Result<(), String> {
    let secs: u32 = a.opt("seconds", 20);
    let mut song = io::new_song();
    (crate::demos::DEMOS[0].build)(&mut song);
    for (rate, q, label) in [(16_000, littletracker_engine::Quality::HIGH, "16 kHz high"), (16_000, littletracker_engine::Quality::LOW, "16 kHz low"), (44_100, littletracker_engine::Quality::HIGH, "44.1 kHz high")] {
        let opt = Options { rate, loops: 9, fade_ms: 0, tail_ms: 0, max_seconds: secs, quality: q };
        let r = render::render(&*song, &opt);
        let s = r.samples.len() as f64 / 2.0 / rate as f64;
        println!("{label:<14} {:>8.1}x realtime on this host ({} s rendered, max {} voices)", s / r.seconds_cpu.max(1e-9), s as u32, r.max_voices);
    }
    // 128-frame blocks at 16 kHz (one Audio 1.0 WRITE), every demo song.
    println!("\nper 128-frame block at 16 kHz, high quality (host wall time, us; block period 8000 us)");
    println!("{:<20} {:>7} {:>7} {:>7} {:>7} {:>7}", "song", "blocks", "avg", "p95", "p99", "max");
    for d in crate::demos::DEMOS {
        let mut song = io::new_song();
        (d.build)(&mut song);
        let mut p: Box<littletracker_engine::Player<12>> = Box::new(littletracker_engine::Player::new(16_000));
        p.play(&*song, 0, 0);
        let mut buf = [0i16; 256];
        let blocks = (secs * 16_000 / 128) as usize;
        let mut t = Vec::with_capacity(blocks);
        for _ in 0..blocks {
            let t0 = std::time::Instant::now();
            p.render(&*song, &mut buf);
            t.push(t0.elapsed().as_secs_f64() * 1e6);
        }
        let avg = t.iter().sum::<f64>() / t.len() as f64;
        t.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let pct = |q: f64| t[((t.len() as f64 * q).ceil() as usize).clamp(1, t.len()) - 1];
        println!("{:<20} {:>7} {:>7.2} {:>7.2} {:>7.2} {:>7.2}", d.title, t.len(), avg, pct(0.95), pct(0.99), t[t.len() - 1]);
    }
    Ok(())
}

/// `lttool demo`: LTRK + LTM1 + WAV + report for every demo song.
pub fn write_demos(dir: &Path, a: &Args) -> Result<(), String> {
    let opt = crate::render_options(a);
    let mut device = opt;
    device.rate = 16_000;
    let mut built = vec![];
    let mut summary = String::from("| Song | Length | Peak dBFS | RMS dBFS | Clipped | Limiter frames | Max voices | LTRK bytes | LTM1 bytes | Result |\n|---|---|---|---|---|---|---|---|---|---|\n");
    let mut failed = vec![];
    for d in crate::demos::DEMOS {
        let mut song = io::new_song();
        (d.build)(&mut song);
        // LTRK round trip must reproduce the same bytes.
        let bytes = io::ltrk_bytes(&song);
        let mut back = io::new_song();
        io::decode_ltrk(&bytes, &mut back).map_err(|e| format!("{}: LTRK decode {e:?}", d.title))?;
        if io::ltrk_bytes(&back) != bytes {
            return Err(format!("{}: LTRK round trip differs", d.title));
        }
        std::fs::write(dir.join(format!("{}.ltrk", d.file)), &bytes).map_err(|e| e.to_string())?;
        let (ltm1, _) = build_ltm1(&[&song], &[], &[])?;
        std::fs::write(dir.join(format!("{}.ltm1", d.file)), &ltm1).map_err(|e| e.to_string())?;

        let r = render::render(&*song, &opt);
        // LTM1 playback must be sample-identical to the editable song.
        let f = Ltm1::open(&ltm1).map_err(|e| format!("{e:?}"))?;
        let bank: Box<HostBank> = Box::new(Bank::new(f).map_err(|e| format!("{e:?}"))?);
        let r2 = render::render(&bank.song(0).ok_or("song 0")?, &opt);
        let identical = r2.samples == r.samples;
        let an = render::analyze(opt.rate, &r.samples, &r.loop_frames);
        let mut problems = an.problems();
        if !identical {
            problems.push("LTM1 render differs from LTRK render".into());
        }
        if !a.flag("no-wav") {
            io::write_wav(&dir.join(format!("{}.wav", d.file)), opt.rate, &r.samples).map_err(|e| e.to_string())?;
            let rd = render::render(&*song, &device);
            io::write_wav(&dir.join(format!("{}-16k.wav", d.file)), device.rate, &rd.samples).map_err(|e| e.to_string())?;
        }
        let mut rep = describe(&song);
        let _ = writeln!(rep, "\nmood          {}", d.mood);
        let _ = writeln!(rep, "loop point    {:?} (frames at {} Hz)", r.loop_frames, opt.rate);
        let _ = writeln!(rep, "body          {:.2} s before the fade", r.body_frames as f64 / opt.rate as f64);
        let _ = writeln!(rep, "max voices    {}", r.max_voices);
        let _ = writeln!(rep, "limiter       {} frames", r.limited);
        let _ = writeln!(rep, "LTM1 == LTRK  {}", if identical { "identical samples" } else { "DIFFERENT" });
        let _ = writeln!(rep, "LTRK bytes    {}", bytes.len());
        let _ = writeln!(rep, "LTM1 bytes    {}", ltm1.len());
        let _ = writeln!(rep, "\nanalysis ({} Hz render):\n{}", opt.rate, an.report());
        let _ = writeln!(rep, "result        {}", if problems.is_empty() { "PASS".to_string() } else { format!("FAIL: {}", problems.join("; ")) });
        let _ = writeln!(rep, "\nreproduce:    lttool demo <dir>   (generator: tools/src/demos/{}.rs)", d.file.replace('-', "_"));
        std::fs::write(dir.join(format!("{}.txt", d.file)), &rep).map_err(|e| e.to_string())?;
        let _ = writeln!(
            summary,
            "| {} | {:.1} s | {:.2} | {:.2} | {} | {} | {} | {} | {} | {} |",
            d.title,
            an.seconds,
            an.peak_dbfs,
            an.rms_dbfs,
            an.clipped_samples,
            r.limited,
            r.max_voices,
            bytes.len(),
            ltm1.len(),
            if problems.is_empty() { "PASS" } else { "FAIL" }
        );
        if !a.flag("quiet") {
            println!("{}: {:.1} s, peak {:.2} dBFS, rms {:.2} dBFS {}", d.title, an.seconds, an.peak_dbfs, an.rms_dbfs, if problems.is_empty() { "PASS".into() } else { problems.join("; ") });
        }
        if !problems.is_empty() {
            failed.push(d.title);
        }
        built.push(song);
    }
    // One bank with every song plus the sound effects (game use).
    let sfx = crate::game_demo::sfx_source();
    let specs: Vec<(usize, u8, u8)> = crate::game_demo::SFX.iter().enumerate().map(|(i, s)| (0, i as u8, s.priority)).collect();
    let refs: Vec<&Song> = built.iter().map(|s| &**s).collect();
    let (bank, st) = build_ltm1(&refs, &[&sfx], &specs)?;
    std::fs::write(dir.join("demo-bank.ltm1"), &bank).map_err(|e| e.to_string())?;
    let _ = writeln!(summary, "\nCombined bank demo-bank.ltm1: {} bytes, {} songs, {} sfx, {} instruments, {} patterns.", bank.len(), refs.len(), specs.len(), st.instruments, st.patterns);
    std::fs::write(dir.join("SUMMARY.md"), &summary).map_err(|e| e.to_string())?;
    print!("{summary}");
    if failed.is_empty() { Ok(()) } else { Err(format!("checks failed: {failed:?}")) }
}
