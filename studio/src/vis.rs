//! Visualization data: spectrum (Goertzel filters over the scope capture,
//! 32 log-spaced bands, shown as 8/16/32), per-voice levels with peak
//! hold, master meters. Integer arithmetic only.
use crate::app::StudioPlayer;
use littletracker_engine::engine::SCOPE;
use littletracker_engine::tables;

pub const BANDS: usize = 32;

pub struct Vis {
    /// Band magnitude 0..=255 (log scale), smoothed.
    pub bands: [u8; BANDS],
    pub peaks: [u8; BANDS],
    pub levels: [u8; 12],
    pub level_peaks: [u8; 12],
    pub master: [u8; 2],
    pub master_peaks: [u8; 2],
    /// Limiter lamp: non-zero for about a second after the soft limiter
    /// acted (counts down per update).
    pub limited: u32,
    coeff: [i32; BANDS],
    window: [i16; SCOPE],
    rate: u32,
    frame: u32,
    /// Millisecond time of the last spectrum update.
    last_ms: u32,
}

/// Spectrum and meter refresh interval (the display runs at 30 fps).
pub const UPDATE_MS: u32 = 33;

/// `(c * s) >> 14` for a Q14 coefficient (|c| <= 2^15) and |s| < 2^30,
/// exact, with two 32-bit multiplies (Cortex-M0+ has no 64-bit multiply).
#[inline(always)]
fn mul_q14(c: i32, s: i32) -> i32 {
    (s >> 14).wrapping_mul(c).wrapping_add(((s & 0x3fff) * c) >> 14)
}

/// 20*log10-like mapping of a linear magnitude (0..=1<<15) to 0..=255
/// over about 60 dB.
fn log_level(v: u32) -> u8 {
    if v == 0 {
        return 0;
    }
    let bits = 32 - v.leading_zeros(); // 1..=32
    // ~6 dB per bit, refined by the next 2 mantissa bits.
    let frac = if bits >= 3 { (v >> (bits - 3)) & 3 } else { 0 };
    let db_steps = bits as i32 * 4 + frac as i32; // quarter bits
    let lo = 4 * 6; // ignore below ~2^6
    let hi = 4 * 16;
    (((db_steps - lo).clamp(0, hi - lo) * 255) / (hi - lo)) as u8
}

impl Vis {
    pub const fn new() -> Self {
        Self {
            bands: [0; BANDS],
            peaks: [0; BANDS],
            levels: [0; 12],
            level_peaks: [0; 12],
            master: [0; 2],
            master_peaks: [0; 2],
            limited: 0,
            coeff: [0; BANDS],
            window: [0; SCOPE],
            rate: 0,
            frame: 0,
            last_ms: 0,
        }
    }

    fn setup(&mut self, rate: u32) {
        self.rate = rate;
        // Hann window, Q15.
        for i in 0..SCOPE {
            let phase = ((i as u64) << 32) / SCOPE as u64;
            let c = tables::sine((phase as u32).wrapping_add(0x4000_0000));
            self.window[i] = ((32767 - c) / 2) as i16;
        }
        // Centre frequencies 60 Hz .. 0.45 * rate, geometric.
        let lo = 60f32;
        let hi = rate as f32 * 0.45;
        for (k, c) in self.coeff.iter_mut().enumerate() {
            let f = lo * pow(hi / lo, k as f32 / (BANDS - 1) as f32);
            // Goertzel: 2 cos(2 pi f / rate), Q14.
            let phase = (f / rate as f32 * 4_294_967_296.0) as u64 as u32;
            *c = 2 * tables::sine(phase.wrapping_add(0x4000_0000)) >> 1;
        }
    }

    /// Refresh at most every [`UPDATE_MS`] (`now_ms` is the platform clock).
    pub fn update(&mut self, p: &mut StudioPlayer, now_ms: u32) {
        if self.rate != p.engine.rate() {
            self.setup(p.engine.rate());
        } else if now_ms.wrapping_sub(self.last_ms) < UPDATE_MS {
            return;
        }
        self.last_ms = now_ms;
        // Peaks and limiter counts since the last update.
        let m = p.engine.take_meters();
        let e = &p.engine;
        self.frame = self.frame.wrapping_add(1);
        // Ordered, windowed capture, oldest first, scaled to 12 bits so the
        // resonators stay below 2^26 (60 Hz band, full-scale input).
        let pos = e.scope_pos;
        let mut x = [0i16; SCOPE];
        for (i, x) in x.iter_mut().enumerate() {
            *x = ((e.scope_master[(pos + i) % SCOPE] as i32 * self.window[i] as i32) >> 18) as i16;
        }
        for k in 0..BANDS {
            let c = self.coeff[k];
            let (mut s1, mut s2) = (0i32, 0i32);
            for &x in &x {
                let s = (x as i32).wrapping_add(mul_q14(c, s1)).wrapping_sub(s2);
                s2 = s1;
                s1 = s;
            }
            let (a, b) = (s1 as i64, s2 as i64);
            let power = a * a + b * b - mul_q14(c, s1) as i64 * b;
            // x was scaled down by 8: scale the magnitude back.
            let mag = isqrt(power.max(0) as u64) / (SCOPE as u64 / 32);
            let v = log_level(mag.min(u32::MAX as u64) as u32);
            // Fast attack, slow fall.
            let b = &mut self.bands[k];
            *b = if v > *b { v } else { b.saturating_sub(10).max(v) };
            let pk = &mut self.peaks[k];
            *pk = if *b >= *pk { *b } else { pk.saturating_sub(3) };
        }
        for (i, v) in e.voices.iter().enumerate() {
            let l = log_level(v.loudness() >> 1);
            let lv = &mut self.levels[i];
            *lv = if l > *lv { l } else { lv.saturating_sub(12).max(l) };
            let pk = &mut self.level_peaks[i];
            *pk = if *lv >= *pk { *lv } else { pk.saturating_sub(4) };
        }
        for s in 0..2 {
            let l = log_level(m.peak[s] as u32);
            self.master[s] = if l > self.master[s] { l } else { self.master[s].saturating_sub(12).max(l) };
            let pk = &mut self.master_peaks[s];
            *pk = if self.master[s] >= *pk { self.master[s] } else { pk.saturating_sub(4) };
        }
        self.limited = if m.limited > 0 { (1000 / UPDATE_MS) as u32 } else { self.limited.saturating_sub(1) };
    }

    /// `n` bands (8, 16 or 32) merged from the 32 computed ones.
    pub fn band(&self, n: usize, i: usize) -> (u8, u8) {
        let per = BANDS / n.clamp(1, BANDS);
        let s = i * per;
        let v = self.bands[s..s + per].iter().copied().max().unwrap_or(0);
        let p = self.peaks[s..s + per].iter().copied().max().unwrap_or(0);
        (v, p)
    }
}

fn isqrt(v: u64) -> u64 {
    littletracker_engine::engine::isqrt(v)
}

/// x^y for the band layout (setup only; no libm in no_std).
fn pow(x: f32, y: f32) -> f32 {
    exp(y * ln(x))
}

fn ln(x: f32) -> f32 {
    // x = m * 2^e, m in [1, 2)
    let bits = x.to_bits();
    let e = ((bits >> 23) & 0xff) as i32 - 127;
    let m = f32::from_bits((bits & 0x007f_ffff) | 0x3f80_0000);
    let t = (m - 1.0) / (m + 1.0);
    let t2 = t * t;
    let s = 2.0 * t * (1.0 + t2 / 3.0 + t2 * t2 / 5.0 + t2 * t2 * t2 / 7.0 + t2 * t2 * t2 * t2 / 9.0);
    s + e as f32 * core::f32::consts::LN_2
}

fn exp(x: f32) -> f32 {
    let k = (x / core::f32::consts::LN_2) as i32;
    let r = x - k as f32 * core::f32::consts::LN_2;
    let mut term = 1.0f32;
    let mut sum = 1.0f32;
    for i in 1..10 {
        term *= r / i as f32;
        sum += term;
    }
    sum * f32::from_bits(((k + 127).clamp(1, 254) as u32) << 23)
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::boxed::Box;

    #[test]
    fn mul_q14_is_exact() {
        for c in [-32768, -20000, -1, 0, 1, 16384, 32767, 32768] {
            for s in [-(1 << 27), -123_456_789, -16385, -1, 0, 1, 16383, 16384, 99_999_999, (1 << 27) - 1] {
                assert_eq!(mul_q14(c, s) as i64, (c as i64 * s as i64) >> 14, "c={c} s={s}");
            }
        }
    }

    #[test]
    fn full_scale_tone_peaks_in_its_band() {
        let mut p: Box<StudioPlayer> = Box::new(StudioPlayer::new(16_000));
        let mut vis = Box::new(Vis::new());
        vis.update(&mut p, 0); // set up the coefficients
        for k in [0usize, 7, 16, 31] {
            let lo = 60f32;
            let hi = 16_000f32 * 0.45;
            let f = lo * pow(hi / lo, k as f32 / (BANDS - 1) as f32);
            for (i, s) in p.engine.scope_master.iter_mut().enumerate() {
                let phase = (f * i as f32 / 16_000.0 * 4_294_967_296.0) as u64 as u32;
                *s = tables::sine(phase) as i16;
            }
            p.engine.scope_pos = 0;
            vis.bands = [0; BANDS];
            vis.update(&mut p, 1000 * (k as u32 + 1));
            // 256 samples at 16 kHz resolve ~62 Hz: low bands overlap, so
            // the tone's band must reach the maximum level, not be unique.
            let top = *vis.bands.iter().max().unwrap();
            assert!(vis.bands[k] + 4 >= top, "band {k}: {:?}", vis.bands);
            if k >= 16 {
                let far = vis.bands.iter().enumerate().filter(|(b, _)| b.abs_diff(k) > 3).map(|(_, v)| *v).max().unwrap();
                assert!(far + 60 < top, "band {k} leaks: {:?}", vis.bands);
            }
            assert!(vis.bands[k] > 200, "band {k} level {}", vis.bands[k]);
        }
    }

    #[test]
    fn math_helpers() {
        assert!((ln(10.0) - 2.302585).abs() < 1e-4);
        assert!((exp(2.0) - 7.389056).abs() < 1e-3);
        assert!((pow(2.0, 0.5) - 1.414213).abs() < 1e-4);
    }

    #[test]
    fn log_level_monotonic() {
        let mut last = 0;
        for k in 0..16 {
            let v = log_level(1 << k);
            assert!(v >= last);
            last = v;
        }
        assert_eq!(log_level(0), 0);
        assert_eq!(log_level(1 << 16), 255);
    }
}
