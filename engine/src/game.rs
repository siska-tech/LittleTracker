//! Game audio: background music and sound effects from LTM1 banks.
//!
//! Voices `0..music_voices` belong to music, the rest to sound effects
//! (one voice per effect slot). A new effect takes a free slot, else the
//! slot with the lowest priority (oldest first) if that priority is not
//! higher than its own. Music can fade in and out, and two songs can
//! crossfade when both fit in the music voices at once; otherwise the
//! crossfade becomes fade-out then fade-in. While an effect with a non-zero
//! duck depth plays, music is lowered by the deepest such depth.
use crate::engine::Engine;
use crate::format::ltm1::Bank;
use crate::player::Clock;
use crate::seq::{Position, Sequencer};
use crate::song::SongView;
use crate::voice::BLOCK;

pub const MAX_SFX_SLOTS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fade {
    gain: u32,
    target: u32,
    /// Gain change per frame (Q16).
    step: u32,
}

impl Fade {
    const FULL: Self = Self { gain: 65536, target: 65536, step: 0 };

    fn to(&mut self, target: u32, frames: u32) {
        self.target = target;
        let diff = self.gain.abs_diff(target);
        self.step = if frames == 0 { diff.max(1) } else { (diff / frames).max(1) };
    }

    fn advance(&mut self, frames: u32) {
        let d = self.step.saturating_mul(frames);
        self.gain = if self.gain < self.target {
            (self.gain + d).min(self.target)
        } else {
            self.gain.saturating_sub(d).max(self.target)
        };
    }
}

struct MusicSlot {
    seq: Sequencer,
    clock: Clock,
    song: Option<u8>,
    channels: usize,
    fade: Fade,
    /// Stop when the fade reaches zero.
    stop_at_silence: bool,
}

impl MusicSlot {
    const fn new() -> Self {
        Self { seq: Sequencer::new(), clock: Clock::ZERO, song: None, channels: 0, fade: Fade::FULL, stop_at_silence: false }
    }
}

#[derive(Clone, Copy)]
struct SfxSlot {
    id: u8,
    priority: u8,
    duck: u8,
    started: u32,
    active: bool,
}

/// Handle of a playing sound effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SfxHandle {
    slot: u8,
    started: u32,
}

pub struct GameAudio<const V: usize> {
    pub engine: Engine<V>,
    music_voices: usize,
    music: [MusicSlot; 2],
    current: usize,
    sfx: [SfxSlot; MAX_SFX_SLOTS],
    sfx_seq: [Sequencer; MAX_SFX_SLOTS],
    sfx_clock: [Clock; MAX_SFX_SLOTS],
    started: u32,
    /// 0..=255.
    pub music_volume: u8,
    pub sfx_volume: u8,
    duck: Fade,
    pub looping: bool,
    pub paused: bool,
    frames: u64,
    /// Song (and its fade-in) to start once the fading music is silent.
    queued: Option<(u8, u32)>,
    /// Rendered segment not yet handed out: (position, length) in frames.
    pending: (u8, u8),
    pending_buf: [i16; 2 * BLOCK],
}

impl<const V: usize> GameAudio<V> {
    /// `music_voices` voices for music, the rest (up to 8) for effects.
    pub fn new(rate: u32, music_voices: usize) -> Self {
        let music_voices = music_voices.min(V);
        let mut g = Self {
            engine: Engine::new(rate),
            music_voices,
            music: [MusicSlot::new(), MusicSlot::new()],
            current: 0,
            sfx: [SfxSlot { id: 0, priority: 0, duck: 0, started: 0, active: false }; MAX_SFX_SLOTS],
            sfx_seq: [const { Sequencer::new() }; MAX_SFX_SLOTS],
            sfx_clock: [Clock::ZERO; MAX_SFX_SLOTS],
            started: 0,
            music_volume: 255,
            sfx_volume: 255,
            duck: Fade::FULL,
            looping: true,
            paused: false,
            frames: 0,
            queued: None,
            pending: (0, 0),
            pending_buf: [0; 2 * BLOCK],
        };
        for (k, s) in g.sfx_seq.iter_mut().enumerate() {
            s.first_voice = music_voices + k;
            s.bank = 1;
            s.no_loop = true;
        }
        g
    }

    pub fn sfx_slots(&self) -> usize {
        (V - self.music_voices).min(MAX_SFX_SLOTS)
    }

    fn ms(&self, ms: u32) -> u32 {
        (ms as u64 * self.engine.rate() as u64 / 1000) as u32
    }

    fn start_slot<const N: usize>(&mut self, slot: usize, bank: &Bank<'_, N>, song: u8, first_voice: usize, fade_ms: u32) -> bool {
        let Some(view) = bank.song(song) else { return false };
        if first_voice + view.info().channels as usize > self.music_voices {
            return false;
        }
        let frames = self.ms(fade_ms);
        let m = &mut self.music[slot];
        m.seq.first_voice = first_voice;
        m.seq.bank = 0;
        m.seq.no_loop = !self.looping;
        m.seq.start(&view, 0, 0);
        m.clock = Clock::ZERO;
        m.song = Some(song);
        m.channels = view.info().channels as usize;
        m.stop_at_silence = false;
        m.fade = Fade { gain: if fade_ms == 0 { 65536 } else { 0 }, ..Fade::FULL };
        m.fade.to(65536, frames);
        true
    }

    /// Start song `song` (fading in over `fade_ms`), replacing any music.
    pub fn play_music<const N: usize>(&mut self, bank: &Bank<'_, N>, song: u8, fade_ms: u32) -> bool {
        self.queued = None;
        self.stop_music_now();
        self.current = 0;
        self.start_slot(0, bank, song, 0, fade_ms)
    }

    fn stop_music_now(&mut self) {
        for m in &mut self.music {
            m.song = None;
        }
        for v in &mut self.engine.voices[..self.music_voices] {
            v.kill();
        }
    }

    /// Fade the music out over `ms`, then stop it.
    pub fn stop_music(&mut self, ms: u32) {
        self.queued = None;
        let frames = self.ms(ms);
        for m in &mut self.music {
            if m.song.is_some() {
                m.fade.to(0, frames);
                m.stop_at_silence = true;
            }
        }
    }

    pub fn fade_music_to(&mut self, level: u8, ms: u32) {
        let frames = self.ms(ms);
        let m = &mut self.music[self.current];
        m.fade.to(level as u32 * 257, frames);
    }

    /// Crossfade to `song` over `ms`. Returns false when it had to fall back
    /// to a sequential fade (not enough music voices for both songs).
    pub fn crossfade<const N: usize>(&mut self, bank: &Bank<'_, N>, song: u8, ms: u32) -> bool {
        let old = self.current;
        let new = 1 - old;
        let used = self.music[old]
            .song
            .and_then(|s| bank.song(s))
            .map_or(0, |v| v.info().channels as usize + self.music[old].seq.first_voice);
        if self.music[old].song.is_some() && self.start_slot(new, bank, song, used, ms) {
            let frames = self.ms(ms);
            self.music[old].fade.to(0, frames);
            self.music[old].stop_at_silence = true;
            self.current = new;
            return true;
        }
        if bank.song(song).is_none() {
            return false;
        }
        if self.music.iter().all(|m| m.song.is_none()) {
            self.play_music(bank, song, ms / 2);
            return false;
        }
        // Sequential: fade out, then the new song fades in from silence.
        self.stop_music(ms / 2);
        self.queued = Some((song, ms / 2));
        false
    }

    pub fn set_loop(&mut self, looping: bool) {
        self.looping = looping;
        for m in &mut self.music {
            m.seq.no_loop = !looping;
        }
    }

    pub fn music_position(&self) -> Option<Position> {
        let m = &self.music[self.current];
        m.song.map(|_| m.seq.pos)
    }

    pub fn music_playing(&self) -> bool {
        self.music.iter().any(|m| m.song.is_some() && !m.seq.ended)
    }

    pub fn seconds(&self) -> u32 {
        (self.frames / self.engine.rate() as u64) as u32
    }

    /// Play effect `id`. `duck` 0..=255 is a ducking depth: while the effect
    /// plays, music gain drops to `1 - duck * 200 / 65536` (255 = 22 %,
    /// 100 = 69 %; 0 = no ducking), in 30 ms, and returns in 300 ms.
    pub fn play_sfx<const N: usize>(&mut self, bank: &Bank<'_, N>, id: u8, duck: u8) -> Option<SfxHandle> {
        let view = bank.sfx(id)?;
        let priority = view.info.priority;
        let slots = self.sfx_slots();
        let slot = (0..slots).find(|&k| !self.sfx[k].active).or_else(|| {
            (0..slots)
                .filter(|&k| self.sfx[k].priority <= priority)
                .min_by_key(|&k| (self.sfx[k].priority, self.sfx[k].started))
        })?;
        self.started = self.started.wrapping_add(1);
        let voice = self.music_voices + slot;
        self.engine.voices[voice].cut(self.engine.rate());
        self.sfx[slot] = SfxSlot { id, priority, duck, started: self.started, active: true };
        self.sfx_seq[slot].first_voice = voice;
        self.sfx_seq[slot].start(&view, 0, 0);
        self.sfx_clock[slot] = Clock::ZERO;
        Some(SfxHandle { slot: slot as u8, started: self.started })
    }

    pub fn stop_sfx(&mut self, h: SfxHandle) {
        let k = h.slot as usize;
        if k < MAX_SFX_SLOTS && self.sfx[k].active && self.sfx[k].started == h.started {
            self.sfx[k].active = false;
            let rate = self.engine.rate();
            self.engine.voices[self.music_voices + k].cut(rate);
        }
    }

    pub fn sfx_playing(&self, h: SfxHandle) -> bool {
        let k = h.slot as usize;
        k < MAX_SFX_SLOTS && self.sfx[k].active && self.sfx[k].started == h.started
    }

    pub fn active_sfx(&self) -> usize {
        self.sfx.iter().filter(|s| s.active).count()
    }

    /// Render interleaved stereo frames. `music` supplies songs (voice bank
    /// 0) and `effects` the sound effects (bank 1); they may be the same bank.
    /// Output is the same however the caller slices its calls: segments are
    /// rendered whole into a small buffer (at most 32 frames of latency for
    /// calls made between segments, e.g. `play_sfx`).
    pub fn render<const N: usize, const M: usize>(&mut self, music: &Bank<'_, N>, effects: &Bank<'_, M>, out: &mut [i16]) {
        let frames = out.len() / 2;
        if self.paused {
            out.fill(0);
            return;
        }
        let mut done = 0;
        while done < frames {
            if self.pending.0 == self.pending.1 {
                let mut buf = [0i16; 2 * BLOCK];
                let n = self.segment(music, effects, &mut buf);
                self.pending_buf = buf;
                self.pending = (0, n as u8);
            }
            let (pos, len) = (self.pending.0 as usize, self.pending.1 as usize);
            let k = (len - pos).min(frames - done);
            out[2 * done..2 * (done + k)].copy_from_slice(&self.pending_buf[2 * pos..2 * (pos + k)]);
            self.pending.0 += k as u8;
            done += k;
        }
    }

    /// One segment: up to the end of the control block or the next tick of
    /// any sequencer. Returns its length in frames.
    fn segment<const N: usize, const M: usize>(&mut self, music: &Bank<'_, N>, effects: &Bank<'_, M>, buf: &mut [i16; 2 * BLOCK]) -> usize {
        let (rate, base) = (self.engine.rate(), self.engine.pitch_base());
        // Ticks due now.
        for si in 0..2 {
            let Some(song) = self.music[si].song else { continue };
            let Some(view) = music.song(song) else {
                self.music[si].song = None;
                continue;
            };
            if self.music[si].clock.left == 0 {
                let m = &mut self.music[si];
                m.seq.tick(&view, &mut self.engine.voices, rate, base);
                m.clock.left = m.clock.next_tick(rate, m.seq.bpm);
                self.apply_music_gain(si, view.info().channels as usize);
            }
        }
        let mut ducking = 0u8;
        for k in 0..self.sfx_slots() {
            if !self.sfx[k].active {
                continue;
            }
            let Some(view) = effects.sfx(self.sfx[k].id) else {
                self.sfx[k].active = false;
                continue;
            };
            if self.sfx_clock[k].left == 0 {
                self.sfx_seq[k].tick(&view, &mut self.engine.voices, rate, base);
                self.sfx_clock[k].left = self.sfx_clock[k].next_tick(rate, self.sfx_seq[k].bpm);
                let v = &mut self.engine.voices[self.music_voices + k];
                v.mix = (v.mix as u32 * (self.sfx_volume as u32 + 1) >> 8) as u8;
                v.bank = 1;
            }
            let voice = &self.engine.voices[self.music_voices + k];
            if self.sfx_seq[k].ended && !voice.active {
                self.sfx[k].active = false;
            } else if self.sfx[k].duck != 0 {
                ducking = ducking.max(self.sfx[k].duck);
            }
        }
        let duck_target = if ducking == 0 { 65536 } else { 65536 - ducking as u32 * 200 };
        if self.duck.target != duck_target {
            let frames = self.ms(if ducking == 0 { 300 } else { 30 });
            self.duck.to(duck_target, frames);
        }
        // Block length: up to the next tick of any sequencer.
        let mut n = self.engine.block_room();
        for m in &self.music {
            if m.song.is_some() {
                n = n.min(m.clock.left as usize);
            }
        }
        for k in 0..self.sfx_slots() {
            if self.sfx[k].active {
                n = n.min(self.sfx_clock[k].left as usize);
            }
        }
        let n = n.max(1);
        // Any view of a bank resolves its instruments.
        let mview = music.song(self.music[self.current].song.unwrap_or(0));
        let eview = effects.sfx(0);
        let empty = crate::song::EmptyView;
        let b0: &dyn SongView = match &mview {
            Some(v) => v,
            None => &empty,
        };
        let b1: &dyn SongView = match &eview {
            Some(v) => v,
            None => &empty,
        };
        self.engine.render_block(&[b0, b1], &mut buf[..2 * n]);
        for m in &mut self.music {
            if m.song.is_some() {
                m.clock.left -= n as u32;
                m.fade.advance(n as u32);
                if m.stop_at_silence && m.fade.gain == 0 {
                    m.song = None;
                    let first = m.seq.first_voice.min(self.music_voices);
                    let last = (first + m.channels).min(self.music_voices);
                    for v in &mut self.engine.voices[first..last] {
                        v.kill();
                    }
                }
            }
        }
        for k in 0..self.sfx_slots() {
            if self.sfx[k].active {
                self.sfx_clock[k].left -= n as u32;
            }
        }
        self.duck.advance(n as u32);
        if let Some((song, fade)) = self.queued {
            if self.music.iter().all(|m| m.song.is_none()) {
                self.queued = None;
                self.current = 0;
                self.start_slot(0, music, song, 0, fade);
            }
        }
        if self.music_playing() {
            self.frames += n as u64;
        }
        n
    }

    fn apply_music_gain(&mut self, slot: usize, channels: usize) {
        let m = &self.music[slot];
        let g = (m.fade.gain as u64 * self.duck.gain as u64 >> 16) * (self.music_volume as u64 + 1) >> 8;
        let first = m.seq.first_voice;
        for v in &mut self.engine.voices[first..(first + channels).min(self.music_voices)] {
            v.mix = ((v.mix as u64 * g) >> 16).min(255) as u8;
            v.bank = 0;
        }
    }
}
