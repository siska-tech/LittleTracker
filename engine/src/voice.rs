//! One synthesis voice: oscillators, envelopes, macros and the per-block
//! gain ramp. Integer only. The sequencer drives a voice once per tick
//! ([`Voice::tick`]); the engine renders it in control blocks of at most
//! [`BLOCK`] frames ([`Voice::render`]).
use crate::instrument::{Adsr, Instrument, Kind, MACROS, MacroKind, Waveform};
#[cfg(feature = "pcm")]
use crate::instrument::LoopMode;
use crate::song::SongView;
use crate::tables::{self, MAX_ATT, SEMITONE};

/// Frames per control block.
pub const BLOCK: usize = 32;

/// Rendering options (Settings > Audio Quality).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quality {
    /// Band-limit pulse and saw edges (PolyBLEP).
    pub polyblep: bool,
    /// Allow linear interpolation for instruments that ask for it.
    pub interpolate: bool,
}

impl Quality {
    pub const HIGH: Self = Self { polyblep: true, interpolate: true };
    pub const LOW: Self = Self { polyblep: false, interpolate: false };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Off,
    Attack,
    Decay,
    Sustain,
    Release,
}

/// ADSR generator, advanced once per control block. Attack is linear in
/// amplitude (Q24 level); decay and release are linear in attenuation
/// (Q8 units of 1/768 octave), i.e. exponential in amplitude.
#[derive(Clone, Copy, Debug)]
pub struct Envelope {
    stage: Stage,
    level: u32,
    att: u32,
    sustain_att: u32,
    rate_per_frame: u32,
    adsr: Adsr,
}

const LEVEL_ONE: u32 = 1 << 24;
const ATT_Q8_MAX: u32 = MAX_ATT << 8;
/// Fast release for note cut and voice stealing (about 3 ms).
const QUICK_MS: u32 = 3;

impl Envelope {
    pub const OFF: Self =
        Self { stage: Stage::Off, level: 0, att: ATT_Q8_MAX, sustain_att: 0, rate_per_frame: 0, adsr: Adsr::ORGAN };

    fn attack_rate(ms: u32, rate: u32) -> u32 {
        ((LEVEL_ONE as u64 * 1000) / (ms as u64 * rate as u64)).max(1) as u32
    }

    fn fall_rate(ms: u32, rate: u32) -> u32 {
        ((ATT_Q8_MAX as u64 * 1000) / (ms as u64 * rate as u64)).max(1) as u32
    }

    pub fn start(&mut self, adsr: Adsr, rate: u32) {
        self.adsr = adsr;
        self.sustain_att = tables::LEVEL_ATT[adsr.sustain.min(127) as usize] as u32 * 256;
        let ms = tables::ENV_MS[adsr.attack.min(127) as usize];
        if ms == 0 {
            self.enter_decay(rate);
        } else {
            self.stage = Stage::Attack;
            self.level = 0;
            self.rate_per_frame = Self::attack_rate(ms, rate);
        }
    }

    fn enter_decay(&mut self, rate: u32) {
        self.level = LEVEL_ONE;
        self.att = 0;
        let ms = tables::ENV_MS[self.adsr.decay.min(127) as usize];
        if ms == 0 || self.sustain_att == 0 {
            self.att = self.sustain_att;
            self.stage = Stage::Sustain;
        } else {
            self.stage = Stage::Decay;
            self.rate_per_frame = Self::fall_rate(ms, rate);
        }
        if self.att >= ATT_Q8_MAX {
            self.stage = Stage::Off;
        }
    }

    pub fn release(&mut self, rate: u32) {
        self.release_ms(tables::ENV_MS[self.adsr.release.min(127) as usize], rate);
    }

    pub fn quick_release(&mut self, rate: u32) {
        self.release_ms(QUICK_MS, rate);
    }

    fn release_ms(&mut self, ms: u32, rate: u32) {
        if self.stage == Stage::Off {
            return;
        }
        if self.stage == Stage::Attack {
            self.att = tables::gain_to_att(self.level >> 8) << 8;
        }
        if ms == 0 {
            self.stage = Stage::Off;
            self.att = ATT_Q8_MAX;
            return;
        }
        self.stage = Stage::Release;
        self.rate_per_frame = Self::fall_rate(ms, rate);
    }

    pub fn is_off(&self) -> bool {
        self.stage == Stage::Off
    }

    pub fn is_releasing(&self) -> bool {
        matches!(self.stage, Stage::Release | Stage::Off)
    }

    /// Advance `n` frames; returns the gain (Q16) at the end of the block.
    pub fn advance(&mut self, n: u32, rate: u32) -> u32 {
        let step = self.rate_per_frame.saturating_mul(n);
        match self.stage {
            Stage::Off => return 0,
            Stage::Attack => {
                self.level = self.level.saturating_add(step);
                if self.level >= LEVEL_ONE {
                    self.enter_decay(rate);
                } else {
                    return self.level >> 8;
                }
            }
            Stage::Decay => {
                self.att = self.att.saturating_add(step);
                if self.att >= self.sustain_att {
                    self.att = self.sustain_att;
                    self.stage = Stage::Sustain;
                }
            }
            Stage::Sustain => {}
            Stage::Release => {
                self.att = self.att.saturating_add(step);
                if self.att >= ATT_Q8_MAX {
                    self.att = ATT_Q8_MAX;
                    self.stage = Stage::Off;
                }
            }
        }
        tables::att_to_gain(self.att >> 8)
    }
}

/// Voice state. Public fields are the sequencer's controls.
#[derive(Clone, Copy, Debug)]
pub struct Voice {
    pub active: bool,
    /// Which bank (`render`'s `banks` index) the instrument comes from.
    pub bank: u8,
    pub inst: u8,
    kind: Kind,
    /// Channel pitch, linear (64 per semitone), from the sequencer.
    pub pitch: i32,
    /// Channel volume 0..=64 (after tremolo and volume slides).
    pub volume: u8,
    /// 0 = left, 128 = centre, 255 = right.
    pub pan: u8,
    /// Mixer gain 0..=255 (255 = unity), set by the owner of the voice.
    pub mix: u8,
    /// Instrument wave / duty override from effect W (0xff = none).
    pub wave_override: u8,
    released: bool,
    macro_pos: [u8; MACROS],
    macro_started: bool,
    ticks: u16,
    // Results of the last tick.
    inc: u32,
    duty: u32,
    wave: u8,
    macro_volume: u8,
    fm_level: u8,
    // Oscillators.
    phase: u32,
    lfsr: u16,
    noise_phase: u32,
    #[cfg(feature = "fm")]
    mod_phase: u32,
    #[cfg(feature = "fm")]
    mod_inc: u32,
    #[cfg(feature = "fm")]
    car_inc: u32,
    #[cfg(feature = "fm")]
    feedback: [i32; 2],
    #[cfg(feature = "fm")]
    mod_env: Envelope,
    #[cfg(feature = "pcm")]
    pcm_pos: u64,
    #[cfg(feature = "pcm")]
    pcm_step: u32,
    #[cfg(feature = "pcm")]
    pcm_back: bool,
    #[cfg(feature = "pcm")]
    pending_pitch: i32,
    env: Envelope,
    gain_l: u32,
    gain_r: u32,
    /// Peak |sample| of the last block (Q15), before pan and mixer gain.
    pub peak: u16,
}

impl Voice {
    pub const OFF: Self = Self {
        active: false,
        bank: 0,
        inst: 0,
        kind: Kind::Psg,
        pitch: 0,
        volume: 64,
        pan: 128,
        mix: 255,
        wave_override: 0xff,
        released: false,
        macro_pos: [0; MACROS],
        macro_started: false,
        ticks: 0,
        inc: 0,
        duty: 0x8000_0000,
        wave: 0,
        macro_volume: 64,
        fm_level: 0,
        phase: 0,
        lfsr: 1,
        noise_phase: 0,
        #[cfg(feature = "fm")]
        mod_phase: 0,
        #[cfg(feature = "fm")]
        mod_inc: 0,
        #[cfg(feature = "fm")]
        car_inc: 0,
        #[cfg(feature = "fm")]
        feedback: [0; 2],
        #[cfg(feature = "fm")]
        mod_env: Envelope::OFF,
        #[cfg(feature = "pcm")]
        pcm_pos: 0,
        #[cfg(feature = "pcm")]
        pcm_step: 0,
        #[cfg(feature = "pcm")]
        pcm_back: false,
        #[cfg(feature = "pcm")]
        pending_pitch: 0,
        env: Envelope::OFF,
        gain_l: 0,
        gain_r: 0,
        peak: 0,
    };

    /// Start a note. `offset` is a sample start offset in frames (effect 9).
    pub fn note_on(&mut self, bank: u8, inst_index: u8, inst: &Instrument, rate: u32, offset: u32) {
        let was_active = self.active && !self.env.is_off();
        self.active = true;
        self.bank = bank;
        self.inst = inst_index;
        self.kind = inst.kind;
        self.released = false;
        self.macro_pos = [0; MACROS];
        self.macro_started = false;
        self.ticks = 0;
        self.wave_override = 0xff;
        self.env.start(inst.adsr, rate);
        // Free-running oscillators keep their phase on retrigger (no step in
        // the waveform); a silent voice starts from phase zero.
        if !was_active {
            self.phase = 0;
            self.lfsr = 1;
            self.noise_phase = 0;
            self.gain_l = 0;
            self.gain_r = 0;
        }
        #[cfg(feature = "fm")]
        {
            self.mod_env.start(inst.fm.mod_env, rate);
            if !was_active {
                self.mod_phase = 0;
                self.feedback = [0; 2];
            }
        }
        #[cfg(feature = "pcm")]
        {
            self.pcm_pos = (offset as u64) << 16;
            self.pcm_back = false;
        }
        #[cfg(not(feature = "pcm"))]
        let _ = offset;
    }

    /// Note off: envelopes enter release, macros pass their release point.
    pub fn release(&mut self, rate: u32) {
        if !self.active || self.released {
            return;
        }
        self.released = true;
        self.env.release(rate);
        #[cfg(feature = "fm")]
        self.mod_env.release(rate);
    }

    /// Note cut: a 3 ms fade, then the voice is free.
    pub fn cut(&mut self, rate: u32) {
        if self.active {
            self.released = true;
            self.env.quick_release(rate);
        }
    }

    /// Silence at once (stop, seek). The next block ramps from zero.
    pub fn kill(&mut self) {
        self.active = false;
        self.env = Envelope::OFF;
        self.gain_l = 0;
        self.gain_r = 0;
        self.peak = 0;
    }

    pub fn is_releasing(&self) -> bool {
        !self.active || self.env.is_releasing()
    }

    /// Current amplitude estimate (for voice stealing): Q16.
    pub fn loudness(&self) -> u32 {
        if !self.active { 0 } else { self.gain_l.max(self.gain_r) }
    }

    /// Final pitch of the last tick (for the piano-roll view).
    pub fn sounding_pitch(&self) -> Option<i32> {
        (self.active && !self.env.is_off()).then_some(self.pitch)
    }

    /// Once per sequencer tick, after the controls were set: advance the
    /// instrument macros and LFOs and recompute the oscillator increments.
    pub fn tick(&mut self, inst: &Instrument, base: u32) {
        if !self.active {
            return;
        }
        // Macro values at the current position; positions advance after use
        // so the first tick of a note uses step 0.
        let value = |k: MacroKind, pos: &[u8; MACROS]| {
            let m = inst.macro_of(k);
            m.is_on().then(|| m.values[pos[k as usize] as usize])
        };
        let mvol = value(MacroKind::Volume, &self.macro_pos).map_or(64, |v| v.min(64));
        let arp = value(MacroKind::Arpeggio, &self.macro_pos).map_or(0, |v| v as i8 as i32);
        let pmac = value(MacroKind::Pitch, &self.macro_pos).map_or(0, |v| v as i8 as i32);
        let duty = value(MacroKind::Duty, &self.macro_pos);
        let wave = value(MacroKind::Wave, &self.macro_pos);
        if self.macro_started {
            for k in 0..MACROS {
                self.macro_pos[k] = inst.macros[k].advance(self.macro_pos[k], self.released);
            }
        } else {
            self.macro_started = true;
            for k in 0..MACROS {
                self.macro_pos[k] = inst.macros[k].advance(0, self.released);
            }
        }
        self.macro_volume = mvol;
        // LFOs (instrument vibrato / tremolo) start after their delay.
        let lfo = |l: &crate::instrument::Lfo, ticks: u16| -> i32 {
            if l.depth == 0 || ticks < l.delay as u16 {
                return 0;
            }
            let phase = ((ticks - l.delay as u16) as u32 * l.speed as u32) << 24;
            tables::sine(phase) * l.depth as i32 >> 15
        };
        let vib = lfo(&inst.vibrato, self.ticks) * 4;
        let trem = lfo(&inst.tremolo, self.ticks);
        if trem != 0 {
            self.macro_volume = (self.macro_volume as i32 + trem).clamp(0, 64) as u8;
        }
        self.ticks = self.ticks.saturating_add(1);

        let pitch = self.pitch
            + inst.transpose as i32 * SEMITONE
            + inst.finetune as i32
            + arp * SEMITONE
            + pmac * 4
            + vib;
        let ov = self.wave_override;
        match self.kind {
            Kind::Psg => {
                self.wave = wave.filter(|&w| w < Waveform::COUNT).unwrap_or(inst.wave);
                let d = if ov != 0xff { ov } else { duty.unwrap_or(inst.duty) };
                self.duty = (d.clamp(1, 255) as u32) << 24;
                self.inc = tables::phase_increment(base, pitch);
            }
            Kind::Wavetable => {
                self.wave = if ov != 0xff { ov } else { wave.unwrap_or(inst.wave) };
                self.inc = tables::phase_increment(base, pitch);
            }
            Kind::Fm => {
                self.inc = tables::phase_increment(base, pitch);
                #[cfg(feature = "fm")]
                {
                    let mult = |m: u8| if m == 0 { 1u64 } else { (m.min(15) as u64) * 2 };
                    self.car_inc = ((self.inc as u64 * mult(inst.fm.carrier_mult)) >> 1).min(0x7fff_ffff) as u32;
                    let mod_pitch = tables::phase_increment(base, pitch + inst.fm.detune as i32);
                    self.mod_inc = ((mod_pitch as u64 * mult(inst.fm.modulator_mult)) >> 1).min(0xffff_ffff) as u32;
                    self.fm_level = if ov != 0xff { ov.min(127) } else { duty.map_or(inst.fm.level, |d| d.min(127)) };
                }
            }
            Kind::Sample => {
                #[cfg(feature = "pcm")]
                {
                    self.pcm_step = 0;
                    self.pending_pitch = pitch;
                }
            }
        }
    }

    /// Render up to [`BLOCK`] frames, adding into interleaved `acc`.
    /// Returns false when the voice has finished (and is now inactive).
    pub fn render(
        &mut self,
        view: &dyn SongView,
        acc: &mut [i32],
        rate: u32,
        quality: Quality,
        scope: Option<&mut [i32; BLOCK]>,
    ) -> bool {
        let n = acc.len() / 2;
        if !self.active || n == 0 {
            return self.active;
        }
        let Some(inst) = view.instrument(self.inst) else {
            self.kill();
            return false;
        };
        let mut buf = [0i32; BLOCK];
        let buf = &mut buf[..n];
        let ended = match self.kind {
            Kind::Psg => {
                self.render_psg(buf, quality);
                false
            }
            Kind::Wavetable => {
                #[cfg(feature = "wavetable")]
                self.render_wave(view.wave(self.wave), buf, quality.interpolate && inst.flags & 1 != 0);
                false
            }
            Kind::Fm => {
                #[cfg(feature = "fm")]
                self.render_fm(buf, inst, rate, n as u32);
                false
            }
            Kind::Sample => {
                #[cfg(feature = "pcm")]
                {
                    self.render_pcm(view, inst, buf, rate, quality.interpolate && inst.flags & 1 != 0)
                }
                #[cfg(not(feature = "pcm"))]
                true
            }
        };
        // Target gain at the end of this block.
        let env = if ended { 0 } else { self.env.advance(n as u32, rate) };
        let mut g = env;
        g = g * self.volume.min(64) as u32 >> 6;
        g = g * inst.volume.min(64) as u32 >> 6;
        g = g * self.macro_volume as u32 >> 6;
        g = g * (self.mix as u32 + 1) >> 8;
        let pan = (self.pan as i32 + inst.pan as i32 - 128).clamp(0, 255) as u8;
        let (pl, pr) = tables::pan_gains(pan);
        let (tl, tr) = (g * pl >> 15, g * pr >> 15);
        // Linear ramp from the previous block's gain (click suppression).
        let (mut gl, mut gr) = (self.gain_l as i32, self.gain_r as i32);
        let (dl, dr) = if n == BLOCK {
            ((tl as i32 - gl) / BLOCK as i32, (tr as i32 - gr) / BLOCK as i32)
        } else {
            ((tl as i32 - gl) / n as i32, (tr as i32 - gr) / n as i32)
        };
        let mut peak = 0i32;
        for (i, &s) in buf.iter().enumerate() {
            gl += dl;
            gr += dr;
            acc[2 * i] += s * (gl >> 2) >> 14;
            acc[2 * i + 1] += s * (gr >> 2) >> 14;
            peak = peak.max(s.abs());
        }
        self.gain_l = tl;
        self.gain_r = tr;
        self.peak = ((peak as u32 * (env >> 1)) >> 15).min(32767) as u16;
        if let Some(scope) = scope {
            for (d, &s) in scope.iter_mut().zip(buf.iter()) {
                *d = s * (env as i32 >> 2) >> 14;
            }
        }
        if ended || (self.env.is_off() && tl == 0 && tr == 0) {
            self.active = false;
        }
        self.active
    }

    fn render_psg(&mut self, buf: &mut [i32], quality: Quality) {
        let inc = self.inc;
        let mut p = self.phase;
        match Waveform::from_u8(self.wave).unwrap_or(Waveform::Pulse) {
            Waveform::Pulse => {
                let d = self.duty;
                let dc = (d >> 16) as i32 - 32768;
                let blep = quality.polyblep && inc >= 1 << 16;
                let div = inc >> 16;
                for s in buf.iter_mut() {
                    let mut v = if p < d { 32767 } else { -32768 };
                    if blep {
                        v += poly_blep(p, inc, div);
                        v -= poly_blep(p.wrapping_sub(d), inc, div);
                    }
                    *s = v - dc;
                    p = p.wrapping_add(inc);
                }
            }
            Waveform::Saw => {
                let blep = quality.polyblep && inc >= 1 << 16;
                let div = inc >> 16;
                for s in buf.iter_mut() {
                    let mut v = (p >> 16) as i32 - 32768;
                    if blep {
                        v -= poly_blep(p, inc, div);
                    }
                    *s = v;
                    p = p.wrapping_add(inc);
                }
            }
            Waveform::Triangle => {
                for s in buf.iter_mut() {
                    let x = (p as i32) ^ ((p as i32) >> 31);
                    *s = (x >> 15) - 32768;
                    p = p.wrapping_add(inc);
                }
            }
            Waveform::Sine => {
                for s in buf.iter_mut() {
                    *s = tables::sine(p);
                    p = p.wrapping_add(inc);
                }
            }
            Waveform::Noise | Waveform::NoiseShort => {
                let tap = if self.wave == Waveform::NoiseShort as u8 { 6 } else { 1 };
                // The LFSR is clocked at 16x the note frequency, at most once
                // per frame.
                let ninc = inc.saturating_mul(16);
                let mut np = self.noise_phase;
                let mut lfsr = self.lfsr;
                for s in buf.iter_mut() {
                    let (next, wrapped) = np.overflowing_add(ninc);
                    np = next;
                    if wrapped || ninc == u32::MAX {
                        let bit = (lfsr ^ (lfsr >> tap)) & 1;
                        lfsr = (lfsr >> 1) | (bit << 14);
                    }
                    *s = if lfsr & 1 != 0 { 24000 } else { -24000 };
                }
                self.noise_phase = np;
                self.lfsr = lfsr;
            }
        }
        self.phase = p;
    }

    #[cfg(feature = "wavetable")]
    fn render_wave(&mut self, data: &[u8], buf: &mut [i32], interpolate: bool) {
        let len = data.len();
        if !len.is_power_of_two() || len < 2 {
            buf.fill(0);
            return;
        }
        let shift = 32 - len.trailing_zeros();
        let mask = len - 1;
        let inc = self.inc;
        let mut p = self.phase;
        if interpolate {
            for s in buf.iter_mut() {
                let i = (p >> shift) as usize;
                let a = data[i] as i8 as i32;
                let b = data[(i + 1) & mask] as i8 as i32;
                let frac = ((p >> (shift - 8)) & 0xff) as i32;
                *s = (a << 8) + (b - a) * frac;
                p = p.wrapping_add(inc);
            }
        } else {
            for s in buf.iter_mut() {
                *s = (data[(p >> shift) as usize] as i8 as i32) << 8;
                p = p.wrapping_add(inc);
            }
        }
        self.phase = p;
    }

    #[cfg(feature = "fm")]
    fn render_fm(&mut self, buf: &mut [i32], inst: &Instrument, rate: u32, n: u32) {
        let menv = self.mod_env.advance(n, rate);
        // 127 -> 2 cycles of phase deviation at full modulator output.
        let depth = (self.fm_level as u32 * 2064 * (menv >> 4)) >> 12;
        let fb_shift = inst.fm.feedback.min(7);
        let (ci, mi) = (self.car_inc, self.mod_inc);
        let (mut pc, mut pm) = (self.phase, self.mod_phase);
        let [mut f1, mut f2] = self.feedback;
        for s in buf.iter_mut() {
            let fb = if fb_shift == 0 { 0 } else { ((f1 + f2) >> 1).wrapping_mul(1 << (fb_shift + 11)) as u32 };
            let m = tables::sine(pm.wrapping_add(fb)) * (menv as i32 >> 1) >> 15;
            f2 = f1;
            f1 = m;
            let off = m.wrapping_mul(depth as i32 >> 1) as u32;
            *s = tables::sine(pc.wrapping_add(off));
            pc = pc.wrapping_add(ci);
            pm = pm.wrapping_add(mi);
        }
        self.phase = pc;
        self.mod_phase = pm;
        self.feedback = [f1, f2];
    }
}

#[cfg(feature = "pcm")]
impl Voice {
    /// Recompute the sample step for the pitch of the last tick.
    fn pcm_step_for(&self, pitch: i32, info: &crate::instrument::SampleInfo, rate: u32) -> u32 {
        let root = (info.root.clamp(1, 108) as i32 - 1) * SEMITONE + info.finetune as i32;
        let base = ((info.rate as u64) << 16) / rate as u64;
        ((base * tables::ratio_q16(pitch - root) as u64) >> 16).min(0x00ff_ffff) as u32
    }

    fn render_pcm(&mut self, view: &dyn SongView, inst: &Instrument, buf: &mut [i32], rate: u32, interpolate: bool) -> bool {
        let Some((info, data)) = view.sample(inst.sample) else {
            buf.fill(0);
            return true;
        };
        if self.pcm_step == 0 {
            self.pcm_step = self.pcm_step_for(self.pending_pitch, info, rate);
        }
        let frames = (data.len() / if info.sixteen { 2 } else { 1 }).min(info.frames as usize) as u64;
        if frames == 0 {
            buf.fill(0);
            return true;
        }
        let read = |i: u64| -> i32 {
            let i = i as usize;
            if info.sixteen {
                i16::from_le_bytes([data[2 * i], data[2 * i + 1]]) as i32
            } else {
                (data[i] as i8 as i32) << 8
            }
        };
        let looping = info.loops() && info.loop_end as u64 <= frames;
        let (ls, le) = ((info.loop_start as u64) << 16, (info.loop_end as u64) << 16);
        let end = frames << 16;
        let step = self.pcm_step as u64;
        let mut pos = self.pcm_pos;
        let mut back = self.pcm_back;
        for (k, s) in buf.iter_mut().enumerate() {
            let i = pos >> 16;
            if i >= frames {
                buf[k..].fill(0);
                self.pcm_pos = pos;
                return true;
            }
            let a = read(i);
            *s = if interpolate {
                let j = if i + 1 < frames { i + 1 } else if looping { info.loop_start as u64 } else { i };
                let frac = ((pos >> 8) & 0xff) as i32;
                a + ((read(j) - a) * frac >> 8)
            } else {
                a
            };
            if back {
                pos = pos.saturating_sub(step);
                if pos < ls {
                    pos = ls + (ls - pos).min(le - ls - 1);
                    back = false;
                }
            } else {
                pos += step;
                if looping && pos >= le {
                    if info.loop_mode == LoopMode::PingPong {
                        pos = le - 1 - (pos - le).min(le - ls - 1);
                        back = true;
                    } else {
                        pos = ls + (pos - le) % (le - ls);
                    }
                } else if !looping && pos >= end {
                    pos = end;
                }
            }
        }
        self.pcm_pos = pos;
        self.pcm_back = back;
        false
    }
}

/// PolyBLEP residual (Q15 amplitude, step height 2) at phase `t` for
/// increment `dt`; `div = dt >> 16` (non-zero).
#[inline(always)]
fn poly_blep(t: u32, dt: u32, div: u32) -> i32 {
    if t < dt {
        let x = (t / div).min(65535);
        let v = 2 * x as i32 - ((x * x) >> 16) as i32 - 65536;
        v >> 1
    } else if t > dt.wrapping_neg() {
        let y = (t.wrapping_neg() / div).min(65535);
        let v = ((y * y) >> 16) as i32 - 2 * y as i32 + 65536;
        v >> 1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_times() {
        let rate = 16_000;
        let mut e = Envelope::OFF;
        // attack index for ~100 ms
        let a = (1..128).find(|&i| tables::ENV_MS[i] >= 100).unwrap() as u8;
        let ms = tables::ENV_MS[a as usize];
        e.start(Adsr::new(a, 0, 127, 0), rate);
        let mut frames = 0;
        while e.advance(BLOCK as u32, rate) < 65536 {
            frames += BLOCK as u32;
            assert!(frames < rate);
        }
        let want = ms * rate / 1000;
        assert!(frames.abs_diff(want) <= BLOCK as u32, "{frames} vs {want}");
        // Release falls 72 dB in the release time.
        let r = (1..128).find(|&i| tables::ENV_MS[i] >= 200).unwrap() as u8;
        e.adsr.release = r;
        e.release(rate);
        let mut frames = 0;
        while e.advance(BLOCK as u32, rate) > 0 {
            frames += BLOCK as u32;
        }
        let want = tables::ENV_MS[r as usize] * rate / 1000;
        assert!(frames.abs_diff(want) <= 2 * BLOCK as u32, "{frames} vs {want}");
    }

    #[test]
    fn polyblep_is_continuous_at_the_edge() {
        let dt = 1u32 << 28; // 1/16 cycle
        let div = dt >> 16;
        // Just before the wrap and just after: residual approaches +-1/2 step.
        assert!(poly_blep(dt.wrapping_neg() + 1, dt, div) < 300);
        assert!(poly_blep(u32::MAX, dt, div) > 32000);
        assert!(poly_blep(0, dt, div) < -32000);
        assert!(poly_blep(dt - 1, dt, div) > -300);
        assert_eq!(poly_blep(1 << 31, dt, div), 0);
    }
}
