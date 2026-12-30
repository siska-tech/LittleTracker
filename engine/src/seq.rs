//! Tracker sequencer: rows, ticks, order list and effects.
//!
//! Effect semantics follow FastTracker II where practical, on a linear
//! pitch scale (64 units per semitone). Differences are listed in
//! docs/EFFECT-REFERENCE.md. The sequencer never renders audio; it sets
//! voice controls once per tick. Timing lives in [`crate::player`].
use crate::instrument::Instrument;
use crate::song::{Cell, Fx, MAX_CHANNELS, NO_LOOP, NO_PATTERN, NOTE_CUT, NOTE_MAX, NOTE_OFF, SongView};
use crate::tables::{self, SEMITONE};
use crate::voice::Voice;

const NO_INST: u8 = 0xff;

/// Commands a row hands to the song-level sequencer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Global {
    pub speed: Option<u8>,
    pub bpm: Option<u8>,
    pub jump: Option<u8>,
    pub break_row: Option<u8>,
    /// Pattern loop target row (E6x).
    pub loop_to: Option<u8>,
    pub volume: Option<u8>,
    pub stop: bool,
}

/// Per-channel playback state; also used alone for sound effects.
#[derive(Clone, Copy, Debug)]
pub struct Channel {
    pub inst: u8,
    pub note: u8,
    pub pitch: i32,
    target: i32,
    pub volume: u8,
    pub pan: u8,
    fx: [Fx; 2],
    memory: [u8; 36],
    vib_pos: u8,
    vib: (u8, u8),
    trem_pos: u8,
    trem: (u8, u8),
    porta: u8,
    delay: u8,
    delayed: Cell,
    cut_tick: u8,
    retrig: u8,
    loop_row: u8,
    loop_count: u8,
    pitch_offset: i32,
    volume_offset: i32,
    /// Mixer gain 0..=255.
    pub mix: u8,
    pub muted: bool,
    /// Last tick's final pitch for displays (None when silent).
    pub shown_pitch: Option<i32>,
}

impl Channel {
    pub const NEW: Self = Self {
        inst: NO_INST,
        note: 0,
        pitch: 0,
        target: 0,
        volume: 64,
        pan: 128,
        fx: [Fx::NONE; 2],
        memory: [0; 36],
        vib_pos: 0,
        vib: (0, 0),
        trem_pos: 0,
        trem: (0, 0),
        porta: 0,
        delay: 0,
        delayed: Cell::EMPTY,
        cut_tick: 0xff,
        retrig: 0,
        loop_row: 0,
        loop_count: 0,
        pitch_offset: 0,
        volume_offset: 0,
        mix: 255,
        muted: false,
        shown_pitch: None,
    };

    /// Reset playback state, keeping the mixer settings.
    pub fn reset(&mut self) {
        let (mix, muted) = (self.mix, self.muted);
        *self = Self::NEW;
        self.mix = mix;
        self.muted = muted;
    }

    fn mem(&mut self, cmd: u8, param: u8) -> u8 {
        let i = match cmd {
            b'0'..=b'9' => cmd - b'0',
            b'A'..=b'Z' => cmd - b'A' + 10,
            _ => return param,
        } as usize;
        if param != 0 {
            self.memory[i] = param;
        }
        self.memory[i]
    }

    fn has(&self, cmd: u8) -> Option<u8> {
        self.fx.iter().find(|f| f.cmd == cmd).map(|f| f.param)
    }

    fn trigger(&mut self, voice: &mut Voice, view: &dyn SongView, bank: u8, rate: u32, note: u8, offset: u32) {
        let Some(inst) = view.instrument(self.inst) else { return };
        self.note = note;
        self.pitch = (note as i32 - 1) * SEMITONE;
        self.target = self.pitch;
        self.vib_pos = 0;
        self.trem_pos = 0;
        voice.note_on(bank, self.inst, inst, rate, offset);
    }

    /// Tick 0 of a row (or the delayed tick of EDx).
    fn start_row(&mut self, cell: Cell, voice: &mut Voice, view: &dyn SongView, bank: u8, rate: u32, row: u8, g: &mut Global) {
        self.fx = cell.fx;
        self.cut_tick = 0xff;
        self.retrig = 0;
        self.pitch_offset = 0;
        self.volume_offset = 0;
        // Note delay: keep the cell for the later tick.
        for f in cell.fx {
            if f.cmd == b'E' && f.param >> 4 == 0xD && f.param & 15 != 0 {
                self.delay = f.param & 15;
                self.delayed = cell;
                self.global_effects(cell, row, g);
                return;
            }
        }
        self.delay = 0;
        self.play_cell(cell, voice, view, bank, rate);
        self.global_effects(cell, row, g);
    }

    fn play_cell(&mut self, cell: Cell, voice: &mut Voice, view: &dyn SongView, bank: u8, rate: u32) {
        if cell.inst != 0 {
            let inst = cell.inst - 1;
            if view.instrument(inst).is_some() {
                self.inst = inst;
                if cell.note == 0 {
                    self.volume = 64;
                }
            }
        }
        let porta = self.fx.iter().any(|f| f.cmd == b'3' || f.cmd == b'5');
        match cell.note {
            0 => {}
            NOTE_OFF => voice.release(rate),
            NOTE_CUT => voice.cut(rate),
            n if n <= NOTE_MAX => {
                if porta && voice.active && !voice.is_releasing() {
                    self.target = (n as i32 - 1) * SEMITONE;
                } else {
                    let offset = self.has(b'9').map_or(0, |p| {
                        let p = self.mem(b'9', p);
                        p as u32 * 256
                    });
                    self.trigger(voice, view, bank, rate, n, offset);
                    if cell.vol == 0 {
                        self.volume = 64;
                    }
                }
            }
            _ => {}
        }
        if cell.vol != 0 {
            self.volume = (cell.vol - 1).min(64);
        }
        // Tick-0 effects.
        for i in 0..2 {
            let Fx { cmd, param } = self.fx[i];
            match cmd {
                b'3' => {
                    self.porta = self.mem(b'3', param);
                }
                b'4' => {
                    let p = self.mem(b'4', param);
                    self.vib = (p >> 4, p & 15);
                }
                b'7' => {
                    let p = self.mem(b'7', param);
                    self.trem = (p >> 4, p & 15);
                }
                b'8' => self.pan = param,
                b'C' => self.volume = param.min(64),
                b'E' => match param >> 4 {
                    0x1 => self.pitch += (param & 15) as i32,
                    0x2 => self.pitch -= (param & 15) as i32,
                    0x9 => self.retrig = param & 15,
                    0xA => self.volume = (self.volume + (param & 15)).min(64),
                    0xB => self.volume = self.volume.saturating_sub(param & 15),
                    0xC => self.cut_tick = param & 15,
                    _ => {}
                },
                b'W' => voice.wave_override = param,
                _ => {}
            }
        }
    }

    fn global_effects(&mut self, cell: Cell, row: u8, g: &mut Global) {
        for f in cell.fx {
            match f.cmd {
                b'B' => g.jump = Some(f.param),
                b'D' => g.break_row = Some(f.param),
                b'F' => match f.param {
                    0 => g.stop = true,
                    1..=0x1f => g.speed = Some(f.param),
                    p => g.bpm = Some(p),
                },
                b'G' => g.volume = Some(f.param.min(64)),
                b'E' if f.param >> 4 == 0x6 => {
                    let x = f.param & 15;
                    if x == 0 {
                        self.loop_row = row;
                    } else if self.loop_count == 0 {
                        self.loop_count = x;
                        g.loop_to = Some(self.loop_row);
                    } else {
                        self.loop_count -= 1;
                        if self.loop_count != 0 {
                            g.loop_to = Some(self.loop_row);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Ticks after the first: slides, vibrato, retrigger, cut, delay.
    fn effect_tick(&mut self, tick: u8, voice: &mut Voice, view: &dyn SongView, bank: u8, rate: u32) {
        if self.delay != 0 && tick == self.delay {
            self.delay = 0;
            let cell = self.delayed;
            self.play_cell(cell, voice, view, bank, rate);
        }
        if tick == self.cut_tick {
            voice.cut(rate);
            self.volume = 0;
        }
        if self.retrig != 0 && tick % self.retrig == 0 && self.note != 0 {
            let note = self.note;
            self.trigger(voice, view, bank, rate, note, 0);
        }
        for i in 0..2 {
            let Fx { cmd, param } = self.fx[i];
            match cmd {
                b'1' => {
                    let p = self.mem(b'1', param);
                    self.pitch = (self.pitch + p as i32 * 4).min(tables::MAX_PITCH);
                }
                b'2' => {
                    let p = self.mem(b'2', param);
                    self.pitch = (self.pitch - p as i32 * 4).max(0);
                }
                b'3' | b'5' => {
                    let step = self.porta as i32 * 4;
                    if self.pitch < self.target {
                        self.pitch = (self.pitch + step).min(self.target);
                    } else {
                        self.pitch = (self.pitch - step).max(self.target);
                    }
                }
                _ => {}
            }
            match cmd {
                b'5' | b'6' | b'A' => {
                    let p = self.mem(b'A', param);
                    let (up, down) = (p >> 4, p & 15);
                    self.volume = if up != 0 { (self.volume + up).min(64) } else { self.volume.saturating_sub(down) };
                }
                _ => {}
            }
        }
    }

    /// Per-tick modulation (arpeggio, vibrato, tremolo) and voice update.
    fn modulate(&mut self, tick: u8, voice: &mut Voice, view: &dyn SongView, global_volume: u8, base: u32) {
        self.pitch_offset = 0;
        self.volume_offset = 0;
        for i in 0..2 {
            let Fx { cmd, param } = self.fx[i];
            match cmd {
                b'0' if param != 0 => {
                    let semis = match tick % 3 {
                        0 => 0,
                        1 => param >> 4,
                        _ => param & 15,
                    };
                    self.pitch_offset += semis as i32 * SEMITONE;
                }
                b'4' | b'6' => {
                    let (speed, depth) = self.vib;
                    if tick != 0 {
                        self.vib_pos = self.vib_pos.wrapping_add(speed * 4);
                    }
                    self.pitch_offset += tables::sine((self.vib_pos as u32) << 24) * depth as i32 * 8 >> 15;
                }
                b'7' => {
                    let (speed, depth) = self.trem;
                    if tick != 0 {
                        self.trem_pos = self.trem_pos.wrapping_add(speed * 4);
                    }
                    self.volume_offset += tables::sine((self.trem_pos as u32) << 24) * depth as i32 * 4 >> 15;
                }
                _ => {}
            }
        }
        voice.pitch = self.pitch + self.pitch_offset;
        voice.volume = (self.volume as i32 + self.volume_offset).clamp(0, 64) as u8;
        voice.pan = self.pan;
        let mix = if self.muted { 0 } else { self.mix as u32 * (global_volume as u32 * 4).min(255) >> 8 };
        voice.mix = mix as u8;
        if let Some(inst) = voice_instrument(voice, view) {
            voice.tick(inst, base);
        }
        self.shown_pitch = voice.sounding_pitch();
    }

    /// One tick of this channel. `cell` is read on tick 0 only.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        tick: u8,
        cell: Option<Cell>,
        row: u8,
        voice: &mut Voice,
        view: &dyn SongView,
        bank: u8,
        rate: u32,
        base: u32,
        global_volume: u8,
        g: &mut Global,
    ) {
        if tick == 0 {
            if let Some(cell) = cell {
                self.start_row(cell, voice, view, bank, rate, row, g);
            }
        } else {
            self.effect_tick(tick, voice, view, bank, rate);
        }
        self.modulate(tick, voice, view, global_volume, base);
    }
}

fn voice_instrument<'a>(voice: &Voice, view: &'a dyn SongView) -> Option<&'a Instrument> {
    if voice.active { view.instrument(voice.inst) } else { None }
}

/// Song position.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    pub order: u8,
    pub row: u8,
    pub tick: u8,
}

/// Song-level sequencer driving `channels` voices starting at `first_voice`.
pub struct Sequencer {
    pub channels: [Channel; MAX_CHANNELS],
    pub pos: Position,
    pub speed: u8,
    pub bpm: u8,
    pub volume: u8,
    pub first_voice: usize,
    pub bank: u8,
    pub ended: bool,
    /// Times the song wrapped to its loop point.
    pub loops: u32,
    /// Stop instead of looping when the song ends.
    pub no_loop: bool,
    /// Loop the current pattern only (pattern play mode in the editor).
    pub loop_pattern: bool,
    next: Option<(u8, u8)>,
    stop_pending: bool,
    started: bool,
}

impl Sequencer {
    pub const fn new() -> Self {
        Self {
            channels: [Channel::NEW; MAX_CHANNELS],
            pos: Position { order: 0, row: 0, tick: 0 },
            speed: 6,
            bpm: 125,
            volume: 64,
            first_voice: 0,
            bank: 0,
            ended: false,
            loops: 0,
            no_loop: false,
            loop_pattern: false,
            next: None,
            stop_pending: false,
            started: false,
        }
    }

    /// Start at `order`, `row` with the song's initial speed and tempo.
    pub fn start(&mut self, view: &dyn SongView, order: u8, row: u8) {
        let info = view.info().sanitized();
        for c in &mut self.channels {
            c.reset();
        }
        self.speed = info.speed;
        self.bpm = info.bpm;
        self.volume = info.volume;
        self.pos = Position { order: order.min(info.order_len - 1), row: row.min(info.rows - 1), tick: 0 };
        self.ended = false;
        self.loops = 0;
        self.next = None;
        self.stop_pending = false;
        self.started = false;
    }

    /// Process one tick. `voices` is the engine's whole voice array.
    pub fn tick(&mut self, view: &dyn SongView, voices: &mut [Voice], rate: u32, base: u32) {
        if self.ended {
            return;
        }
        if self.started {
            self.advance(view);
            if self.ended {
                for c in 0..usize::from(view.info().channels).min(MAX_CHANNELS) {
                    if let Some(v) = voices.get_mut(self.first_voice + c) {
                        v.release(rate);
                    }
                }
                return;
            }
        }
        self.started = true;
        let info = view.info().sanitized();
        let tick = self.pos.tick;
        let mut g = Global::default();
        for c in 0..usize::from(info.channels) {
            let Some(voice) = voices.get_mut(self.first_voice + c) else { break };
            let cell = (tick == 0).then(|| {
                let pattern = view.order(self.pos.order, c as u8);
                if pattern == NO_PATTERN { Cell::EMPTY } else { view.cell(pattern, self.pos.row) }
            });
            self.channels[c].tick(tick, cell, self.pos.row, voice, view, self.bank, rate, base, self.volume, &mut g);
        }
        if tick == 0 {
            self.apply(g, &info);
        }
    }

    fn apply(&mut self, g: Global, info: &crate::song::Info) {
        if let Some(s) = g.speed {
            self.speed = s.clamp(1, 31);
        }
        if let Some(b) = g.bpm {
            self.bpm = b.max(32);
        }
        if let Some(v) = g.volume {
            self.volume = v;
        }
        if g.stop {
            self.stop_pending = true;
            return;
        }
        if let Some(row) = g.loop_to {
            self.next = Some((self.pos.order, row));
        } else if g.jump.is_some() || g.break_row.is_some() {
            let order = g.jump.unwrap_or(self.pos.order.wrapping_add(1));
            let row = g.break_row.filter(|&r| r < info.rows).unwrap_or(0);
            self.next = Some((order, row));
        }
    }

    fn advance(&mut self, view: &dyn SongView) {
        let info = view.info().sanitized();
        self.pos.tick += 1;
        if self.pos.tick < self.speed {
            return;
        }
        self.pos.tick = 0;
        let (mut order, mut row) = match self.next.take() {
            Some(n) => n,
            None if self.pos.row + 1 >= info.rows => (self.pos.order.wrapping_add(1), 0),
            None => (self.pos.order, self.pos.row + 1),
        };
        if core::mem::take(&mut self.stop_pending) && !self.loop_pattern {
            // F00: the song stops after this row.
            self.ended = true;
            return;
        }
        if self.loop_pattern && order != self.pos.order {
            order = self.pos.order;
        }
        if order >= info.order_len {
            if info.loop_order == NO_LOOP || self.no_loop {
                self.ended = true;
                return;
            }
            order = info.loop_order;
            self.loops += 1;
        }
        if row >= info.rows {
            row = 0;
        }
        self.pos.order = order;
        self.pos.row = row;
    }
}

impl Default for Sequencer {
    fn default() -> Self {
        Self::new()
    }
}
