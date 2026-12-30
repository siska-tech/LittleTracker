//! Offline rendering and audio checks.
use littletracker_engine::song::{NO_LOOP, SongView};
use littletracker_engine::{Player, Quality};
use std::time::Instant;

/// Song voices + 4 preview voices (see `Player`).
pub type HostPlayer = Player<12>;

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub rate: u32,
    /// Stop after this many passes through the loop point.
    pub loops: u32,
    /// Fade-out length after the last loop (looping songs) in ms.
    pub fade_ms: u32,
    /// Silence/release tail after a non-looping song ends, in ms.
    pub tail_ms: u32,
    pub max_seconds: u32,
    pub quality: Quality,
}

impl Default for Options {
    fn default() -> Self {
        Self { rate: 44_100, loops: 1, fade_ms: 4000, tail_ms: 1500, max_seconds: 600, quality: Quality::HIGH }
    }
}

pub struct Rendered {
    #[allow(dead_code)]
    pub rate: u32,
    pub samples: Vec<i16>,
    /// Frame at which each loop jump happened.
    pub loop_frames: Vec<usize>,
    /// Frames before the fade/tail began.
    pub body_frames: usize,
    pub limited: u64,
    pub clipped: u64,
    pub max_voices: usize,
    /// Host wall time spent rendering.
    pub seconds_cpu: f64,
}

pub fn render(view: &dyn SongView, opt: &Options) -> Rendered {
    let mut p = Box::new(HostPlayer::new(opt.rate));
    p.engine.quality = opt.quality;
    p.play(view, 0, 0);
    let looping = view.info().loop_order != NO_LOOP;
    let block = 256usize;
    let mut buf = vec![0i16; block * 2];
    let mut out = Vec::new();
    let mut loop_frames = Vec::new();
    let mut limited = 0u64;
    let mut clipped = 0u64;
    let mut max_voices = 0;
    let max_frames = opt.max_seconds as usize * opt.rate as usize;
    let t0 = Instant::now();
    let mut seen_loops = 0;
    // Body: until the requested loop count or the end.
    while out.len() / 2 < max_frames {
        p.render(view, &mut buf);
        let m = p.engine.take_meters();
        limited += m.limited as u64;
        clipped += m.clipped as u64;
        max_voices = max_voices.max(p.engine.active_voices());
        out.extend_from_slice(&buf);
        if p.seq.loops > seen_loops {
            seen_loops = p.seq.loops;
            loop_frames.push(out.len() / 2);
            if seen_loops >= opt.loops {
                break;
            }
        }
        if !p.playing {
            break;
        }
    }
    let body_frames = out.len() / 2;
    let tail = if looping && p.playing { opt.fade_ms } else { opt.tail_ms } as usize * opt.rate as usize / 1000;
    let fade = looping && p.playing;
    let mut done = 0;
    while done < tail {
        p.render(view, &mut buf);
        for f in 0..block {
            let g = if fade { 1.0 - ((done + f) as f64 / tail as f64).min(1.0) } else { 1.0 };
            // Equal-loudness-ish curve so the fade sounds even.
            let g = g * g;
            buf[2 * f] = (buf[2 * f] as f64 * g) as i16;
            buf[2 * f + 1] = (buf[2 * f + 1] as f64 * g) as i16;
        }
        out.extend_from_slice(&buf);
        done += block;
    }
    Rendered {
        rate: opt.rate,
        samples: out,
        loop_frames,
        body_frames,
        limited,
        clipped,
        max_voices,
        seconds_cpu: t0.elapsed().as_secs_f64(),
    }
}

/// Measurements of a rendered stereo signal.
#[derive(Clone, Debug, Default)]
pub struct Analysis {
    pub frames: usize,
    pub seconds: f64,
    pub peak: i32,
    pub peak_dbfs: f64,
    pub rms_dbfs: f64,
    /// Samples at full scale (|s| >= 32767).
    pub clipped_samples: usize,
    pub dc: [f64; 2],
    /// Longest run of near silence (|s| < 8), seconds; excluding the end.
    pub longest_silence: f64,
    pub leading_silence: f64,
    /// Largest sample-to-sample step, as a fraction of full scale.
    pub max_step: f64,
    /// Per loop point: step at the seam / 99.9th percentile step.
    pub seam_ratio: Vec<f64>,
    pub left_right_corr: f64,
}

fn db(v: f64) -> f64 {
    if v <= 0.0 { -120.0 } else { 20.0 * (v / 32768.0).log10() }
}

pub fn analyze(rate: u32, s: &[i16], loops: &[usize]) -> Analysis {
    let frames = s.len() / 2;
    let mut a = Analysis { frames, seconds: frames as f64 / rate as f64, ..Default::default() };
    if frames == 0 {
        return a;
    }
    let mut sum_sq = 0f64;
    let mut sum = [0f64; 2];
    let mut lr = (0f64, 0f64, 0f64);
    let mut run = 0usize;
    let mut longest = 0usize;
    let mut leading = None;
    let mut steps: Vec<u32> = Vec::with_capacity(frames);
    for f in 0..frames {
        let l = s[2 * f] as i32;
        let r = s[2 * f + 1] as i32;
        for (k, v) in [l, r].into_iter().enumerate() {
            a.peak = a.peak.max(v.abs());
            if v.abs() >= 32767 {
                a.clipped_samples += 1;
            }
            sum[k] += v as f64;
            sum_sq += (v as f64) * (v as f64);
        }
        lr.0 += l as f64 * r as f64;
        lr.1 += (l as f64).powi(2);
        lr.2 += (r as f64).powi(2);
        if l.abs() < 8 && r.abs() < 8 {
            run += 1;
        } else {
            if leading.is_none() {
                leading = Some(f);
            }
            longest = longest.max(run);
            run = 0;
        }
        if f > 0 {
            let d = (l - s[2 * f - 2] as i32).unsigned_abs().max((r - s[2 * f - 1] as i32).unsigned_abs());
            steps.push(d);
        }
    }
    let leading = leading.unwrap_or(frames);
    // The leading run is reported separately; the trailing run is the tail.
    a.longest_silence = longest.saturating_sub(if longest == leading { leading } else { 0 }) as f64 / rate as f64;
    a.leading_silence = leading as f64 / rate as f64;
    a.peak_dbfs = db(a.peak as f64);
    a.rms_dbfs = db((sum_sq / (2.0 * frames as f64)).sqrt());
    a.dc = [sum[0] / frames as f64 / 32768.0, sum[1] / frames as f64 / 32768.0];
    a.left_right_corr = if lr.1 > 0.0 && lr.2 > 0.0 { lr.0 / (lr.1 * lr.2).sqrt() } else { 1.0 };
    let mut sorted = steps.clone();
    sorted.sort_unstable();
    let p999 = sorted[(sorted.len() * 999 / 1000).min(sorted.len().saturating_sub(1))].max(1) as f64;
    a.max_step = *sorted.last().unwrap_or(&0) as f64 / 32768.0;
    for &lf in loops {
        if lf >= 2 && lf < frames {
            // Worst step within ±8 frames of the seam.
            let lo = lf.saturating_sub(8).max(1);
            let hi = (lf + 8).min(frames - 1);
            let worst = (lo..hi).map(|f| steps[f - 1]).max().unwrap_or(0) as f64;
            a.seam_ratio.push(worst / p999);
        }
    }
    a
}

impl Analysis {
    pub fn report(&self) -> String {
        let mut o = String::new();
        use std::fmt::Write;
        let _ = writeln!(o, "duration      {:.2} s ({} frames)", self.seconds, self.frames);
        let _ = writeln!(o, "peak          {} ({:.2} dBFS)", self.peak, self.peak_dbfs);
        let _ = writeln!(o, "rms           {:.2} dBFS", self.rms_dbfs);
        let _ = writeln!(o, "clipped       {} samples", self.clipped_samples);
        let _ = writeln!(o, "dc offset     L {:+.5} R {:+.5} (full scale)", self.dc[0], self.dc[1]);
        let _ = writeln!(o, "lead silence  {:.3} s", self.leading_silence);
        let _ = writeln!(o, "max gap       {:.3} s (inner silence)", self.longest_silence);
        let _ = writeln!(o, "max step      {:.3} FS", self.max_step);
        let _ = writeln!(o, "L/R corr      {:.3}", self.left_right_corr);
        for (i, r) in self.seam_ratio.iter().enumerate() {
            let _ = writeln!(o, "loop seam {}   {:.2}x the 99.9th percentile step", i + 1, r);
        }
        o
    }

    /// Pass/fail gates used for the demo songs.
    pub fn problems(&self) -> Vec<String> {
        let mut p = Vec::new();
        if self.clipped_samples > 0 {
            p.push(format!("{} clipped samples", self.clipped_samples));
        }
        if self.peak_dbfs < -12.0 {
            p.push(format!("too quiet: peak {:.1} dBFS", self.peak_dbfs));
        }
        if self.rms_dbfs < -30.0 {
            p.push(format!("too quiet: rms {:.1} dBFS", self.rms_dbfs));
        }
        if self.dc.iter().any(|d| d.abs() > 0.002) {
            p.push(format!("DC offset {:?}", self.dc));
        }
        if self.leading_silence > 0.25 {
            p.push(format!("leading silence {:.2} s", self.leading_silence));
        }
        if self.longest_silence > 2.0 {
            p.push(format!("silent gap {:.2} s", self.longest_silence));
        }
        for r in &self.seam_ratio {
            if *r > 4.0 {
                p.push(format!("loop seam discontinuity {r:.1}x"));
            }
        }
        p
    }
}
