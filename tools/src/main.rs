//! `lttool` — LittleTracker host tool.
//!
//! ```text
//! lttool render <song.ltrk|.mod|bank.ltm1[:song]> <out.wav> [--rate N] [--loops N] [--fade MS] [--low]
//! lttool info <file>              lttool validate <file>...
//! lttool convert <out.ltm1> <song.ltrk>... [--sfx <src.ltrk>:<pattern>:<priority>]...
//! lttool import-mod <in.mod> <out.ltrk>
//! lttool demo <out-dir> [--rate N]  (five original demo songs + bank + reports)
//! lttool presets <out-dir>          (preset bank LTRK + a WAV preview per preset)
//! lttool analyze <file.wav> [--loop-frame N]...
//! lttool fuzz [--cases N] [--seed N]
//! lttool bench [--seconds N]
//! lttool game-demo <out-dir>        (game audio API scenarios rendered to WAV)
//! lttool screens <out-dir> [--scale N]  (Studio screenshots, host simulation)
//! lttool video <out.mp4> [--fps N]      (scripted Studio tour, host simulation)
//! ```
// Song-authoring helpers: a toolkit, not every helper is used by every song.
#[allow(dead_code)]
mod demos;
#[allow(dead_code)]
mod dsl;
mod fuzz;
mod game_demo;
mod info;
mod io;
mod render;
mod shots;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn usage() -> ExitCode {
    eprintln!("{}", include_str!("usage.txt"));
    ExitCode::from(2)
}

pub struct Args {
    pub pos: Vec<String>,
    pub opts: Vec<(String, String)>,
    pub flags: Vec<String>,
}

impl Args {
    fn parse(v: &[String]) -> Self {
        let mut a = Args { pos: vec![], opts: vec![], flags: vec![] };
        let mut i = 0;
        while i < v.len() {
            let s = &v[i];
            if let Some(name) = s.strip_prefix("--") {
                const FLAGS: &[&str] = &["low", "quiet", "no-wav"];
                if FLAGS.contains(&name) {
                    a.flags.push(name.into());
                } else {
                    let val = v.get(i + 1).cloned().unwrap_or_default();
                    a.opts.push((name.into(), val));
                    i += 1;
                }
            } else {
                a.pos.push(s.clone());
            }
            i += 1;
        }
        a
    }
    pub fn opt<T: std::str::FromStr>(&self, name: &str, default: T) -> T {
        self.opts.iter().rev().find(|(n, _)| n == name).and_then(|(_, v)| v.parse().ok()).unwrap_or(default)
    }
    pub fn all(&self, name: &str) -> Vec<String> {
        self.opts.iter().filter(|(n, _)| n == name).map(|(_, v)| v.clone()).collect()
    }
    pub fn flag(&self, name: &str) -> bool {
        self.flags.iter().any(|f| f == name)
    }
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = argv.first() else { return usage() };
    let args = Args::parse(&argv[1..]);
    let r = match cmd.as_str() {
        "render" => cmd_render(&args),
        "info" => info::cmd_info(&args),
        "validate" => info::cmd_validate(&args),
        "convert" => info::cmd_convert(&args),
        "import-mod" => info::cmd_import_mod(&args),
        "demo" => cmd_demo(&args),
        "presets" => info::cmd_presets(&args),
        "analyze" => cmd_analyze(&args),
        "fuzz" => fuzz::cmd_fuzz(&args),
        "bench" => info::cmd_bench(&args),
        "game-demo" => game_demo::cmd_game_demo(&args),
        "screens" => shots::cmd_screens(&args),
        "video" => shots::cmd_video(&args),
        _ => return usage(),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

pub fn render_options(a: &Args) -> render::Options {
    let mut o = render::Options::default();
    o.rate = a.opt("rate", o.rate).clamp(8000, 96_000);
    o.loops = a.opt("loops", o.loops).max(1);
    o.fade_ms = a.opt("fade", o.fade_ms);
    o.max_seconds = a.opt("max-seconds", o.max_seconds);
    if a.flag("low") {
        o.quality = littletracker_engine::Quality::LOW;
    }
    o
}

fn cmd_render(a: &Args) -> Result<(), String> {
    let [input, out] = &a.pos[..] else { return Err("render <input> <out.wav>".into()) };
    let opt = render_options(a);
    let r = info::render_any(input, &opt)?;
    io::write_wav(Path::new(out), opt.rate, &r.samples).map_err(|e| e.to_string())?;
    let an = render::analyze(opt.rate, &r.samples, &r.loop_frames);
    print!("{}", an.report());
    println!("limiter       {} frames, clip counter {}", r.limited, r.clipped);
    println!("render speed  {:.1}x realtime (host)", an.seconds / r.seconds_cpu.max(1e-9));
    Ok(())
}

fn cmd_analyze(a: &Args) -> Result<(), String> {
    let [input] = &a.pos[..] else { return Err("analyze <file.wav>".into()) };
    let data = std::fs::read(input).map_err(|e| e.to_string())?;
    let (rate, ch, s) = io::read_wav(&data)?;
    let s = if ch == 1 { s.iter().flat_map(|&v| [v, v]).collect() } else { s };
    let loops: Vec<usize> = a.all("loop-frame").iter().filter_map(|v| v.parse().ok()).collect();
    let an = render::analyze(rate, &s, &loops);
    print!("{}", an.report());
    let p = an.problems();
    if p.is_empty() {
        println!("result        PASS");
        Ok(())
    } else {
        Err(format!("FAIL: {}", p.join("; ")))
    }
}

fn cmd_demo(a: &Args) -> Result<(), String> {
    let [dir] = &a.pos[..] else { return Err("demo <out-dir>".into()) };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    info::write_demos(&dir, a)
}
