//! Song playback: sample-accurate tick timing around the sequencer and the
//! engine, plus note preview channels for the editor.
use crate::engine::Engine;
use crate::seq::{Channel, Global, Position, Sequencer};
use crate::song::{Cell, SongView};
use crate::voice::BLOCK;

/// Tick clock. A tick lasts 2.5 / bpm seconds = rate * 5 / (2 * bpm)
/// frames; the remainder is carried exactly, so there is no drift.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clock {
    /// Frames until the next tick.
    pub left: u32,
    rem: u32,
    den: u32,
}

impl Clock {
    pub const ZERO: Self = Self { left: 0, rem: 0, den: 0 };

    pub fn next_tick(&mut self, rate: u32, bpm: u8) -> u32 {
        let den = 2 * bpm.max(32) as u32;
        if self.den != 0 && self.den != den {
            // Keep the fractional phase across a tempo change.
            self.rem = (self.rem as u64 * den as u64 / self.den as u64) as u32;
        }
        self.den = den;
        let num = rate * 5 + self.rem;
        self.rem = num % den;
        num / den
    }
}

/// Preview (jam) channels the editor plays on top of the song.
pub const PREVIEW: usize = 4;

pub struct Player<const V: usize> {
    pub engine: Engine<V>,
    pub seq: Sequencer,
    pub playing: bool,
    pub paused: bool,
    clock: Clock,
    /// Frames rendered while playing (the song clock).
    pub frames: u64,
    preview: [Channel; PREVIEW],
    preview_tick: [u8; PREVIEW],
    idle_tick: u8,
    /// Rendered segment not yet handed out: (position, length) in frames.
    pending: (u8, u8),
    pending_buf: [i16; 2 * BLOCK],
}

impl<const V: usize> Player<V> {
    pub const fn new(rate: u32) -> Self {
        Self {
            engine: Engine::new(rate),
            seq: Sequencer::new(),
            playing: false,
            paused: false,
            clock: Clock::ZERO,
            frames: 0,
            preview: [Channel::NEW; PREVIEW],
            preview_tick: [0; PREVIEW],
            idle_tick: 0,
            pending: (0, 0),
            pending_buf: [0; 2 * BLOCK],
        }
    }

    pub fn rate(&self) -> u32 {
        self.engine.rate()
    }

    /// Change the output rate; stops playback.
    pub fn set_rate(&mut self, rate: u32) {
        self.stop();
        self.engine.set_rate(rate);
        self.pending = (0, 0);
    }

    /// First voice used for previews (after the song's channels).
    pub const fn preview_voice(slot: usize) -> usize {
        V - PREVIEW + slot
    }

    /// Start from `order`/`row`. Speed, tempo and global volume are those in
    /// effect when the song reaches that order linearly from the start.
    pub fn play(&mut self, view: &dyn SongView, order: u8, row: u8) {
        self.stop_voices();
        self.seq.start(view, order, row);
        let (speed, bpm, volume) = scan_globals(view, order, row);
        self.seq.speed = speed;
        self.seq.bpm = bpm;
        self.seq.volume = volume;
        self.clock = Clock::default();
        self.clock.left = 0;
        self.engine.align();
        self.pending = (0, 0);
        self.playing = true;
        self.paused = false;
        self.frames = 0;
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.paused = false;
        let rate = self.rate();
        for v in &mut self.engine.voices[..V - PREVIEW] {
            v.cut(rate);
        }
    }

    pub fn pause(&mut self, paused: bool) {
        self.paused = paused && self.playing;
    }

    fn stop_voices(&mut self) {
        for v in &mut self.engine.voices[..V - PREVIEW] {
            v.kill();
        }
    }

    pub fn position(&self) -> Position {
        self.seq.pos
    }

    pub fn seconds(&self) -> u32 {
        (self.frames / self.rate() as u64) as u32
    }

    /// Play `note` (cell numbering) with instrument `inst` on preview `slot`.
    pub fn preview_on(&mut self, view: &dyn SongView, slot: usize, inst: u8, note: u8) {
        let Some(voice_index) = V.checked_sub(PREVIEW).map(|b| b + slot % PREVIEW) else { return };
        let slot = slot % PREVIEW;
        let cell = Cell { note, inst: inst + 1, ..Cell::EMPTY };
        let mut g = Global::default();
        let (rate, base) = (self.rate(), self.engine.pitch_base());
        self.preview[slot].tick(0, Some(cell), 0, &mut self.engine.voices[voice_index], view, 0, rate, base, 64, &mut g);
        self.preview_tick[slot] = 1;
    }

    pub fn preview_off(&mut self, slot: usize) {
        let rate = self.rate();
        if let Some(v) = self.engine.voices.get_mut(Self::preview_voice(slot % PREVIEW)) {
            v.release(rate);
        }
    }

    pub fn preview_all_off(&mut self) {
        for s in 0..PREVIEW {
            self.preview_off(s);
        }
    }

    fn tick(&mut self, view: &dyn SongView) {
        let (rate, base) = (self.rate(), self.engine.pitch_base());
        if self.playing && !self.paused {
            self.seq.tick(view, &mut self.engine.voices, rate, base);
            if self.seq.ended {
                self.playing = false;
            }
        }
        for slot in 0..PREVIEW {
            let vi = Self::preview_voice(slot);
            if !self.engine.voices[vi].active {
                continue;
            }
            let mut g = Global::default();
            let t = self.preview_tick[slot];
            self.preview[slot].tick(t, None, 0, &mut self.engine.voices[vi], view, 0, rate, base, 64, &mut g);
            // Tick 0 only ever starts a preview note.
            self.preview_tick[slot] = if t == u8::MAX { 1 } else { t + 1 };
        }
        self.idle_tick = self.idle_tick.wrapping_add(1);
    }

    /// Render interleaved stereo `out` (any even length). The result does
    /// not depend on how the caller slices its calls: segments (up to the
    /// end of a 32-frame control block or the next tick) are rendered whole
    /// into a small buffer. Controls changed between calls (preview notes,
    /// mutes) take effect at the next segment, at most 32 frames later.
    pub fn render(&mut self, view: &dyn SongView, out: &mut [i16]) {
        let mut done = 0;
        let frames = out.len() / 2;
        while done < frames {
            if self.paused {
                out[2 * done..].fill(0);
                return;
            }
            if self.pending.0 == self.pending.1 {
                if self.clock.left == 0 {
                    self.tick(view);
                    let bpm = if self.playing { self.seq.bpm } else { self.seq.bpm.max(32) };
                    self.clock.left = self.clock.next_tick(self.rate(), bpm);
                }
                let n = self.engine.block_room().min(self.clock.left as usize);
                self.engine.render_block(&[view], &mut self.pending_buf[..2 * n]);
                self.clock.left -= n as u32;
                if self.playing {
                    self.frames += n as u64;
                }
                self.pending = (0, n as u8);
            }
            let (pos, len) = (self.pending.0 as usize, self.pending.1 as usize);
            let k = (len - pos).min(frames - done);
            out[2 * done..2 * (done + k)].copy_from_slice(&self.pending_buf[2 * pos..2 * (pos + k)]);
            self.pending.0 += k as u8;
            done += k;
        }
    }
}

/// Speed, tempo and global volume in effect at `order`/`row` when the song
/// is played straight from the start (jumps are not followed).
pub fn scan_globals(view: &dyn SongView, order: u8, row: u8) -> (u8, u8, u8) {
    let info = view.info().sanitized();
    let (mut speed, mut bpm, mut volume) = (info.speed, info.bpm, info.volume);
    for o in 0..=order.min(info.order_len - 1) {
        let last = if o == order { row } else { info.rows };
        for r in 0..last {
            for c in 0..info.channels {
                let p = view.order(o, c);
                if p == crate::song::NO_PATTERN {
                    continue;
                }
                for f in view.cell(p, r).fx {
                    match (f.cmd, f.param) {
                        (b'F', 1..=0x1f) => speed = f.param,
                        (b'F', p) if p >= 0x20 => bpm = p,
                        (b'G', p) => volume = p.min(64),
                        _ => {}
                    }
                }
            }
        }
    }
    (speed, bpm, volume)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_has_no_drift() {
        for rate in [11_025, 16_000, 22_050, 44_100] {
            for bpm in [32u8, 99, 125, 150, 255] {
                let mut c = Clock::default();
                let ticks = 2 * bpm as u64 * 60; // exactly 300 seconds of ticks... per 5 s * 60
                let total: u64 = (0..ticks).map(|_| c.next_tick(rate, bpm) as u64).sum();
                // ticks * rate * 5 / (2 * bpm) = 300 * rate exactly
                assert_eq!(total, 300 * rate as u64, "rate {rate} bpm {bpm}");
            }
        }
    }
}
