//! Voice pool and master mixer.
use crate::song::SongView;
use crate::tables;
use crate::voice::{BLOCK, Quality, Voice};

/// Samples kept for the oscilloscope (per voice and master).
pub const SCOPE: usize = 256;

/// Output statistics, cleared with [`Engine::take_meters`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Meters {
    /// Largest |sample| per side since the last take (i16 scale).
    pub peak: [u16; 2],
    /// Sum of squares >> 8 and the frame count (RMS = sqrt(sum * 256 / n)).
    pub sum_sq: [u64; 2],
    pub frames: u32,
    /// Frames where the soft limiter acted.
    pub limited: u32,
    /// Frames that reached full scale after limiting.
    pub clipped: u32,
}

impl Meters {
    pub const ZERO: Self = Self { peak: [0; 2], sum_sq: [0; 2], frames: 0, limited: 0, clipped: 0 };

    /// RMS in i16 units.
    pub fn rms(&self, side: usize) -> u32 {
        if self.frames == 0 {
            return 0;
        }
        isqrt((self.sum_sq[side] << 8) / self.frames as u64) as u32
    }
}

pub fn isqrt(v: u64) -> u64 {
    if v < 2 {
        return v;
    }
    let mut x = v;
    let mut y = x.div_ceil(2);
    while y < x {
        x = y;
        y = (x + v / x) / 2;
    }
    x
}

pub struct Engine<const V: usize> {
    rate: u32,
    base: u32,
    pub quality: Quality,
    pub voices: [Voice; V],
    /// Master gain Q16 (65536 = unity) and the value being ramped to.
    master: u32,
    master_target: u32,
    /// DC blocker state per side: previous input and output (Q15).
    dc: [(i32, i64); 2],
    dc_coeff: i32,
    meters: Meters,
    /// Oscilloscope capture (when enabled): master (mono) and per voice.
    pub capture: bool,
    /// Frames into the current control block of the fixed grid.
    grid: u32,
    pub scope_master: [i16; SCOPE],
    /// Per-voice capture (feature `voice-scope`, off by default: 512 B per voice).
    #[cfg(feature = "voice-scope")]
    pub scope_voice: [[i16; SCOPE]; V],
    pub scope_pos: usize,
    acc: [i32; 2 * BLOCK],
}

/// Mix headroom: a full-scale voice is 1/4 of full scale at unity master.
const HEADROOM_SHIFT: u32 = 2;
/// Soft limiter knee (i16 units).
const KNEE: i32 = 24_576;

impl<const V: usize> Engine<V> {
    pub const VOICES: usize = V;

    pub const fn new(rate: u32) -> Self {
        let rate = if rate < 4_000 { 4_000 } else if rate > 192_000 { 192_000 } else { rate };
        Self {
            rate,
            base: tables::pitch_base(rate),
            quality: Quality::HIGH,
            voices: [Voice::OFF; V],
            master: 65536 * 2,
            master_target: 65536 * 2,
            dc: [(0, 0); 2],
            // 1 - 2 pi 8 Hz / rate, Q15.
            dc_coeff: 32768 - { let d = 32768 * 50 / rate as i32; if d < 1 { 1 } else { d } },
            meters: Meters::ZERO,
            capture: false,
            grid: 0,
            scope_master: [0; SCOPE],
            #[cfg(feature = "voice-scope")]
            scope_voice: [[0; SCOPE]; V],
            scope_pos: 0,
            acc: [0; 2 * BLOCK],
        }
    }

    pub const fn rate(&self) -> u32 {
        self.rate
    }

    /// Change the output rate in place (the device learns its rate only
    /// after ACQUIRE). Silences every voice.
    pub fn set_rate(&mut self, rate: u32) {
        let rate = rate.clamp(4_000, 192_000);
        self.rate = rate;
        self.base = tables::pitch_base(rate);
        self.dc_coeff = 32768 - (32768 * 50 / rate as i32).max(1);
        self.dc = [(0, 0); 2];
        self.grid = 0;
        for v in &mut self.voices {
            *v = Voice::OFF;
        }
    }

    /// Frames left in the current control block. Control blocks lie on a
    /// fixed 32-frame grid (split further only at sequencer ticks), so the
    /// output does not depend on how callers slice their `render` calls.
    pub const fn block_room(&self) -> usize {
        BLOCK - self.grid as usize
    }

    /// Restart the control-block grid (start of a song or a render).
    pub fn align(&mut self) {
        self.grid = 0;
    }

    /// Base for `tables::phase_increment` at this rate.
    pub const fn pitch_base(&self) -> u32 {
        self.base
    }

    /// Master gain, Q16. Default 2.0 (with 12 dB mix headroom).
    pub fn set_master(&mut self, gain_q16: u32) {
        self.master_target = gain_q16.min(65536 * 8);
    }

    pub fn master(&self) -> u32 {
        self.master_target
    }

    pub fn take_meters(&mut self) -> Meters {
        core::mem::take(&mut self.meters)
    }

    pub fn meters(&self) -> &Meters {
        &self.meters
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    pub fn silence(&mut self) {
        for v in &mut self.voices {
            v.kill();
        }
        self.dc = [(0, 0); 2];
    }

    /// Render `out.len() / 2` interleaved stereo frames (at most [`BLOCK`]).
    /// `banks[v.bank]` supplies the instruments of voice `v`.
    pub fn render_block(&mut self, banks: &[&dyn SongView], out: &mut [i16]) {
        let n = (out.len() / 2).min(BLOCK);
        let acc = &mut self.acc[..2 * n];
        acc.fill(0);
        let (rate, quality) = (self.rate, self.quality);
        #[cfg(feature = "voice-scope")]
        let capture = self.capture;
        #[cfg(feature = "voice-scope")]
        let mut scope_buf = [0i32; BLOCK];
        #[cfg_attr(not(feature = "voice-scope"), allow(unused_variables))]
        for (vi, voice) in self.voices.iter_mut().enumerate() {
            if !voice.active {
                continue;
            }
            let Some(view) = banks.get(voice.bank as usize) else {
                voice.kill();
                continue;
            };
            #[cfg(feature = "voice-scope")]
            let scope = if capture { Some(&mut scope_buf) } else { None };
            #[cfg(not(feature = "voice-scope"))]
            let scope = None;
            voice.render(*view, acc, rate, quality, scope);
            #[cfg(feature = "voice-scope")]
            if capture {
                let mut pos = self.scope_pos;
                for &s in &scope_buf[..n] {
                    self.scope_voice[vi][pos] = s.clamp(-32768, 32767) as i16;
                    pos = (pos + 1) % SCOPE;
                }
                scope_buf = [0; BLOCK];
            }
        }
        #[cfg(feature = "voice-scope")]
        if capture {
            for (vi, voice) in self.voices.iter().enumerate() {
                if !voice.active {
                    let mut pos = self.scope_pos;
                    for _ in 0..n {
                        self.scope_voice[vi][pos] = 0;
                        pos = (pos + 1) % SCOPE;
                    }
                }
            }
        }
        self.mix_master(out, n);
        self.grid = (self.grid + n as u32) % BLOCK as u32;
    }

    /// Master stage over `self.acc`: gain ramp, DC blocker, soft limiter.
    fn mix_master(&mut self, out: &mut [i16], n: usize) {
        let capture = self.capture;
        // Silence fast path: no input and a DC blocker whose output already
        // rounds to zero (|y| < 0.5 LSB; it only decays from there) give
        // exact zeros, without the per-frame 64-bit arithmetic.
        let settled = |(x1, y1): (i32, i64)| x1 == 0 && (-(1 << 14)..(1 << 14)).contains(&y1);
        if settled(self.dc[0]) && settled(self.dc[1]) && self.acc[..2 * n].iter().all(|&v| v == 0) {
            out[..2 * n].fill(0);
            self.dc = [(0, 0); 2];
            self.master = self.master_target;
            self.meters.frames += n as u32;
            if capture {
                for i in 0..n {
                    self.scope_master[(self.scope_pos + i) % SCOPE] = 0;
                }
                self.scope_pos = (self.scope_pos + n) % SCOPE;
            }
            return;
        }
        // Master: gain ramp, DC blocker, soft limiter, saturation.
        let (m0, m1) = (self.master as i64, self.master_target as i64);
        let dm = (m1 - m0) / n as i64;
        let mut m = m0;
        let c = self.dc_coeff;
        for i in 0..n {
            m += dm;
            let gain = if i + 1 == n { m1 } else { m };
            let mut mono = 0i32;
            for side in 0..2 {
                let x = ((self.acc[2 * i + side] as i64 * gain) >> (16 + HEADROOM_SHIFT)) as i32;
                // Output kept in Q15 so rounding cannot accumulate into DC.
                let (x1, y1) = self.dc[side];
                let yq = (((x - x1) as i64) << 15) + ((y1 * c as i64) >> 15);
                self.dc[side] = (x, yq);
                let y = ((yq + (1 << 14)) >> 15).clamp(-(1 << 24), 1 << 24) as i32;
                let a = y.abs();
                let mut v = y;
                if a > KNEE {
                    self.meters.limited += (side == 0) as u32;
                    // Rational knee: approaches 32767 asymptotically.
                    let over = a - KNEE;
                    let room = 32767 - KNEE;
                    let soft = KNEE + (over as i64 * room as i64 / (over + room) as i64) as i32;
                    v = if y < 0 { -soft } else { soft };
                }
                if v >= 32767 || v <= -32767 {
                    self.meters.clipped += (side == 0) as u32;
                }
                let s = v.clamp(-32768, 32767) as i16;
                out[2 * i + side] = s;
                let abs = s.unsigned_abs();
                self.meters.peak[side] = self.meters.peak[side].max(abs);
                self.meters.sum_sq[side] += (abs as u64 * abs as u64) >> 8;
                mono += s as i32;
            }
            if capture {
                self.scope_master[(self.scope_pos + i) % SCOPE] = (mono >> 1) as i16;
            }
        }
        self.master = m1 as u32;
        self.meters.frames += n as u32;
        if capture {
            self.scope_pos = (self.scope_pos + n) % SCOPE;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dc_blocker_has_no_rounding_bias() {
        // Feed a long offset-free signal through the master stage and check
        // that the output mean stays at zero (the old floor-rounded filter
        // drifted by about rate / 100 LSB).
        let mut e: Engine<1> = Engine::new(44_100);
        let mut out = [0i16; 2 * BLOCK];
        let mut sum = 0i64;
        let mut n = 0i64;
        for k in 0..4000 {
            // Inject a symmetric square wave straight into the accumulator.
            for i in 0..BLOCK {
                let v = if ((k * BLOCK + i) / 50) % 2 == 0 { 4000 } else { -4000 };
                e.acc[2 * i] = v;
                e.acc[2 * i + 1] = v;
            }
            e.mix_master(&mut out, BLOCK);
            for i in 0..BLOCK {
                sum += out[2 * i] as i64;
                n += 1;
            }
        }
        let mean = sum as f64 / n as f64;
        assert!(mean.abs() < 2.0, "mean {mean}");
    }

    #[test]
    fn isqrt_exact() {
        for v in [0u64, 1, 2, 3, 4, 15, 16, 17, 1 << 40, u32::MAX as u64] {
            let r = isqrt(v);
            assert!(r * r <= v && (r + 1) * (r + 1) > v);
        }
    }
}
