//! Instrument designer: list, parameters by synthesis type, ADSR graph,
//! macro step editor and preset loading. Note keys preview the sound.
use crate::app::Studio;
use crate::font::Face;
use crate::fmt::Buf;
use crate::gfx::{Band, W};
use crate::i18n::S;
use crate::input::{Key, KeyEvent};
use littletracker_engine::instrument::{MacroKind, MACRO_LEN, NONE};
use littletracker_engine::song::{Song, MAX_INSTRUMENTS};
use littletracker_engine::{presets, Instrument, Kind, Waveform};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum F {
    Name,
    Kind,
    Source,
    Duty,
    Volume,
    Pan,
    Attack,
    Decay,
    Sustain,
    Release,
    Transpose,
    Finetune,
    VibSpeed,
    VibDepth,
    VibDelay,
    TremSpeed,
    TremDepth,
    TremDelay,
    Interp,
    FmCar,
    FmMod,
    FmLevel,
    FmFb,
    ModA,
    ModD,
    ModS,
    ModR,
    Macro,
    Preset,
}

use F::*;

const COMMON_HEAD: [F; 3] = [Preset, Name, Kind];
const COMMON_TAIL: [F; 14] =
    [Volume, Pan, Attack, Decay, Sustain, Release, Transpose, Finetune, VibSpeed, VibDepth, VibDelay, TremSpeed, TremDepth, Macro];

fn fields(kind: Kind, out: &mut [F; 40]) -> usize {
    let mut n = 0;
    let mut push = |f: F, n: &mut usize| {
        out[*n] = f;
        *n += 1;
    };
    for f in COMMON_HEAD {
        push(f, &mut n);
    }
    match kind {
        Kind::Psg => {
            push(Source, &mut n);
            push(Duty, &mut n);
        }
        Kind::Wavetable => {
            push(Source, &mut n);
            push(Interp, &mut n);
        }
        Kind::Fm => {
            for f in [FmCar, FmMod, FmLevel, FmFb, ModA, ModD, ModS, ModR] {
                push(f, &mut n);
            }
        }
        Kind::Sample => {
            push(Source, &mut n);
            push(Interp, &mut n);
        }
    }
    for f in COMMON_TAIL {
        push(f, &mut n);
    }
    push(TremDelay, &mut n);
    n
}

fn label(f: F) -> S {
    match f {
        Name => S::Name,
        Kind => S::Kind,
        Source => S::Wave,
        Duty => S::Duty,
        Volume => S::Volume,
        Pan => S::Pan,
        Attack => S::Attack,
        Decay => S::Decay,
        Sustain => S::Sustain,
        Release => S::Release,
        Transpose => S::Transpose,
        Finetune => S::Finetune,
        VibSpeed | VibDepth | VibDelay => S::Vibrato,
        TremSpeed | TremDepth | TremDelay => S::Tremolo,
        Interp => S::Interp,
        FmCar => S::FmCarrier,
        FmMod => S::FmModulator,
        FmLevel => S::FmLevel,
        FmFb => S::FmFeedback,
        ModA | ModD | ModS | ModR => S::ModEnv,
        Macro => S::Macro,
        Preset => S::Presets,
    }
}

const MACRO_NAMES: [S; 5] = [S::MacroVolume, S::MacroArp, S::MacroPitch, S::MacroDuty, S::MacroWave];
const WAVEFORMS: [S; 6] = [S::WfPulse, S::WfTriangle, S::WfSaw, S::WfSine, S::WfNoise, S::WfNoiseShort];

const LIST_W: i32 = 98;
const FIELD_Y: i32 = 18;
const FIELD_H: i32 = 16;
const FIELDS_SHOWN: i32 = 11;
const GRAPH_Y: i32 = 198;
const GRAPH_H: i32 = 90;

/// Signed macros store two's complement bytes.
fn macro_signed(kind: u8) -> bool {
    kind == MacroKind::Arpeggio as u8 || kind == MacroKind::Pitch as u8
}

fn macro_range(kind: u8) -> (i32, i32) {
    match kind {
        0 => (0, 64),
        1 => (-24, 24),
        2 => (-64, 64),
        3 => (0, 255),
        _ => (0, 15),
    }
}

impl Studio {
    fn inst_fields(&self, song: &Song) -> ([F; 40], usize) {
        let mut out = [Name; 40];
        let n = fields(song.instruments[self.inst as usize].kind, &mut out);
        (out, n)
    }

    fn edit_inst(&mut self, song: &mut Song, f: impl FnOnce(&mut Instrument)) {
        let i = self.inst as usize;
        let before = song.instruments[i];
        let mut after = before;
        f(&mut after);
        if after != before {
            self.undo.instrument(song, self.inst);
            song.instruments[i] = after;
            self.modified = true;
        }
    }

    fn adjust(&mut self, song: &mut Song, field: F, d: i32) {
        let wave_count = song.wave_count().max(1) as i32;
        let sample_count = song.sample_count().max(1) as i32;
        let presets_n = presets::COUNT as i32;
        if field == Preset {
            self.preset = (self.preset as i32 + d).rem_euclid(presets_n) as u8;
            return;
        }
        if field == Macro && !self.macro_edit {
            self.macro_kind = (self.macro_kind as i32 + d).rem_euclid(5) as u8;
            return;
        }
        let add = |v: u8, lo: i32, hi: i32| (v as i32 + d).clamp(lo, hi) as u8;
        let adds = |v: i8, lo: i32, hi: i32| (v as i32 + d).clamp(lo, hi) as i8;
        self.edit_inst(song, |i| match field {
            Kind => {
                let k = (i.kind as i32 + d).rem_euclid(4) as u8;
                i.kind = littletracker_engine::Kind::from_u8(k).unwrap_or(littletracker_engine::Kind::Psg);
                i.wave = 0;
            }
            Source => match i.kind {
                littletracker_engine::Kind::Psg => i.wave = (i.wave as i32 + d).rem_euclid(Waveform::COUNT as i32) as u8,
                littletracker_engine::Kind::Wavetable => i.wave = (i.wave as i32 + d).rem_euclid(wave_count) as u8,
                littletracker_engine::Kind::Sample => i.sample = (i.sample as i32 + d).rem_euclid(sample_count) as u8,
                _ => {}
            },
            Duty => i.duty = add(i.duty, 1, 255),
            Volume => i.volume = add(i.volume, 0, 64),
            Pan => i.pan = add(i.pan, 0, 255),
            Attack => i.adsr.attack = add(i.adsr.attack, 0, 127),
            Decay => i.adsr.decay = add(i.adsr.decay, 0, 127),
            Sustain => i.adsr.sustain = add(i.adsr.sustain, 0, 127),
            Release => i.adsr.release = add(i.adsr.release, 0, 127),
            Transpose => i.transpose = adds(i.transpose, -48, 48),
            Finetune => i.finetune = adds(i.finetune, -64, 64),
            VibSpeed => i.vibrato.speed = add(i.vibrato.speed, 0, 255),
            VibDepth => i.vibrato.depth = add(i.vibrato.depth, 0, 255),
            VibDelay => i.vibrato.delay = add(i.vibrato.delay, 0, 255),
            TremSpeed => i.tremolo.speed = add(i.tremolo.speed, 0, 255),
            TremDepth => i.tremolo.depth = add(i.tremolo.depth, 0, 64),
            TremDelay => i.tremolo.delay = add(i.tremolo.delay, 0, 255),
            Interp => i.flags ^= littletracker_engine::instrument::FLAG_INTERPOLATE,
            FmCar => i.fm.carrier_mult = add(i.fm.carrier_mult, 0, 15),
            FmMod => i.fm.modulator_mult = add(i.fm.modulator_mult, 0, 15),
            FmLevel => i.fm.level = add(i.fm.level, 0, 127),
            FmFb => i.fm.feedback = add(i.fm.feedback, 0, 7),
            ModA => i.fm.mod_env.attack = add(i.fm.mod_env.attack, 0, 127),
            ModD => i.fm.mod_env.decay = add(i.fm.mod_env.decay, 0, 127),
            ModS => i.fm.mod_env.sustain = add(i.fm.mod_env.sustain, 0, 127),
            ModR => i.fm.mod_env.release = add(i.fm.mod_env.release, 0, 127),
            _ => {}
        });
    }

    fn key_macro(&mut self, song: &mut Song, ev: KeyEvent) {
        let k = self.macro_kind as usize;
        let m = song.instruments[self.inst as usize].macros[k];
        let (lo, hi) = macro_range(self.macro_kind);
        let signed = macro_signed(self.macro_kind);
        let pos = self.macro_pos as usize;
        match ev.key {
            Key::Esc | Key::Enter => self.macro_edit = false,
            Key::Left => self.macro_pos = self.macro_pos.saturating_sub(1),
            Key::Right => self.macro_pos = (self.macro_pos + 1).min((m.len.max(1) - 1).max(0)).min(MACRO_LEN as u8 - 1),
            Key::Up | Key::Down => {
                let d = if ev.key == Key::Up { 1 } else { -1 } * if ev.shift { 8 } else { 1 };
                let kind = self.macro_kind;
                self.edit_inst(song, |i| {
                    let mm = &mut i.macros[k];
                    if mm.len == 0 {
                        mm.len = 1;
                    }
                    let cur = if signed { mm.values[pos] as i8 as i32 } else { mm.values[pos] as i32 };
                    let v = (cur + d).clamp(lo, hi);
                    mm.values[pos] = v as u8;
                    let _ = kind;
                });
            }
            Key::Char('+') | Key::Char('=') => self.edit_inst(song, |i| {
                let mm = &mut i.macros[k];
                mm.len = (mm.len + 1).min(MACRO_LEN as u8);
            }),
            Key::Char('-') => self.edit_inst(song, |i| {
                let mm = &mut i.macros[k];
                mm.len = mm.len.saturating_sub(1);
                if mm.loop_start != NONE && mm.loop_start >= mm.len {
                    mm.loop_start = NONE;
                }
                if mm.release != NONE && mm.release >= mm.len {
                    mm.release = NONE;
                }
            }),
            Key::Char('l') => self.edit_inst(song, |i| {
                let mm = &mut i.macros[k];
                mm.loop_start = if mm.loop_start == pos as u8 { NONE } else { pos as u8 };
            }),
            Key::Char('r') => self.edit_inst(song, |i| {
                let mm = &mut i.macros[k];
                mm.release = if mm.release == pos as u8 { NONE } else { pos as u8 };
            }),
            Key::Delete => self.edit_inst(song, |i| i.macros[k] = littletracker_engine::Macro::OFF),
            _ => {}
        }
        let len = song.instruments[self.inst as usize].macros[k].len;
        self.macro_pos = self.macro_pos.min(len.max(1) - 1);
    }

    pub fn key_instrument(&mut self, song: &mut Song, ev: KeyEvent) {
        if self.macro_edit {
            self.key_macro(song, ev);
            return;
        }
        let (list, n) = self.inst_fields(song);
        self.inst_field = self.inst_field.min(n as u8 - 1);
        let field = list[self.inst_field as usize];
        match ev.key {
            Key::Up => self.inst_field = self.inst_field.saturating_sub(1),
            Key::Down => self.inst_field = (self.inst_field + 1).min(n as u8 - 1),
            Key::Tab | Key::PageDown => {
                self.inst = (self.inst + if ev.shift { MAX_INSTRUMENTS as u8 - 1 } else { 1 }) % MAX_INSTRUMENTS as u8;
            }
            Key::PageUp => self.inst = (self.inst + MAX_INSTRUMENTS as u8 - 1) % MAX_INSTRUMENTS as u8,
            Key::Left | Key::Right => {
                let d = if ev.key == Key::Right { 1 } else { -1 } * if ev.shift { 10 } else { 1 };
                self.adjust(song, field, d);
            }
            Key::Enter => match field {
                Preset => {
                    let p = presets::preset(self.preset as usize);
                    self.edit_inst(song, |i| *i = p);
                    self.say(S::PresetLoaded);
                }
                Name => self.text_edit = Some(2),
                Macro => {
                    self.macro_edit = true;
                    self.macro_pos = 0;
                }
                _ => {}
            },
            Key::Delete if field == Macro => {
                let k = self.macro_kind as usize;
                self.edit_inst(song, |i| i.macros[k] = littletracker_engine::Macro::OFF);
            }
            Key::Char(c) if !ev.ctrl => {
                if let Some(note) = self.piano_note(c) {
                    let inst = self.inst;
                    self.jam_press(song, c, note, inst);
                }
            }
            _ => {}
        }
    }

    fn field_value(&self, song: &Song, f: F, s: &mut Buf<32>) {
        let i = &song.instruments[self.inst as usize];
        let l = self.lang();
        match f {
            Name => {
                let end = i.name.iter().position(|&c| c == 0).unwrap_or(16);
                s.bytes(&i.name[..end]);
                if self.text_edit == Some(2) {
                    s.push(b'_');
                }
            }
            Kind => {
                s.str(
                    match i.kind {
                        littletracker_engine::Kind::Psg => S::KindPsg,
                        littletracker_engine::Kind::Wavetable => S::KindWave,
                        littletracker_engine::Kind::Fm => S::KindFm,
                        littletracker_engine::Kind::Sample => S::KindSample,
                    }
                    .get(l),
                );
            }
            Source => match i.kind {
                littletracker_engine::Kind::Psg => {
                    s.str(WAVEFORMS[(i.wave as usize).min(5)].get(l));
                }
                littletracker_engine::Kind::Wavetable => {
                    s.str("W").hex2(i.wave);
                }
                _ => {
                    s.str("S").hex2(i.sample);
                }
            },
            Duty => {
                s.num(i.duty as u32 * 100 / 256).push(b'%');
            }
            Volume => {
                s.num(i.volume as u32);
            }
            Pan => {
                s.signed(i.pan as i32 - 128);
            }
            Attack | Decay | Release | ModA | ModD | ModR => {
                let v = match f {
                    Attack => i.adsr.attack,
                    Decay => i.adsr.decay,
                    Release => i.adsr.release,
                    ModA => i.fm.mod_env.attack,
                    ModD => i.fm.mod_env.decay,
                    _ => i.fm.mod_env.release,
                };
                let ms = littletracker_engine::tables::ENV_MS[v as usize];
                s.num(v as u32).str(" (");
                if ms >= 1000 {
                    s.num(ms / 1000).push(b'.').num(ms % 1000 / 100).str("s)");
                } else {
                    s.num(ms).str("ms)");
                }
            }
            Sustain | ModS => {
                let v = if f == Sustain { i.adsr.sustain } else { i.fm.mod_env.sustain };
                s.num(v as u32 * 100 / 127).push(b'%');
            }
            Transpose => {
                s.signed(i.transpose as i32);
            }
            Finetune => {
                s.signed(i.finetune as i32);
            }
            VibSpeed => {
                s.str("spd ").num(i.vibrato.speed as u32);
            }
            VibDepth => {
                s.str("dep ").num(i.vibrato.depth as u32);
            }
            VibDelay => {
                s.str("dly ").num(i.vibrato.delay as u32);
            }
            TremSpeed => {
                s.str("spd ").num(i.tremolo.speed as u32);
            }
            TremDepth => {
                s.str("dep ").num(i.tremolo.depth as u32);
            }
            TremDelay => {
                s.str("dly ").num(i.tremolo.delay as u32);
            }
            Interp => {
                s.str(if i.flags & 1 != 0 { S::On.get(l) } else { S::Off.get(l) });
            }
            FmCar | FmMod => {
                let m = if f == FmCar { i.fm.carrier_mult } else { i.fm.modulator_mult };
                if m == 0 {
                    s.str("x0.5");
                } else {
                    s.push(b'x').num(m as u32);
                }
            }
            FmLevel => {
                s.num(i.fm.level as u32);
            }
            FmFb => {
                s.num(i.fm.feedback as u32);
            }
            Macro => {
                s.str(MACRO_NAMES[self.macro_kind as usize].get(l));
                let m = &i.macros[self.macro_kind as usize];
                s.str(" [").num(m.len as u32).push(b']');
            }
            Preset => {
                s.num(self.preset as u32 + 1).push(b' ').str(presets::NAMES[self.preset as usize]);
            }
        }
    }

    pub fn paint_instrument(&self, song: &Song, face: &Face<'_>, b: &mut Band) {
        let th = self.theme();
        // Instrument list.
        let vis = 31;
        let top = (self.inst as i32 - vis / 2).clamp(0, MAX_INSTRUMENTS as i32 - vis);
        for v in 0..vis {
            let k = top + v;
            let y = 18 + v * 9;
            if !b.touches(y, 9) {
                continue;
            }
            let sel = k == self.inst as i32;
            b.fill(0, y, LIST_W, 9, if sel { th.sel } else { th.panel });
            let ins = &song.instruments[k as usize];
            let mut s = Buf::<20>::new();
            s.hex2(k as u8 + 1).push(b' ');
            let end = ins.name.iter().position(|&c| c == 0).unwrap_or(16).min(13);
            s.bytes(&ins.name[..end]);
            let empty = *ins == Instrument::EMPTY;
            b.text6(2, y + 1, s.as_str(), if sel { th.accent } else if empty { th.dim } else { th.fg });
        }
        b.vline(LIST_W, 18, 284, th.line);
        // Fields.
        let (list, n) = self.inst_fields(song);
        let ftop = (self.inst_field as i32 - FIELDS_SHOWN / 2).clamp(0, (n as i32 - FIELDS_SHOWN).max(0));
        for v in 0..FIELDS_SHOWN.min(n as i32) {
            let k = (ftop + v) as usize;
            let y = FIELD_Y + v * FIELD_H;
            if !b.touches(y, FIELD_H) {
                continue;
            }
            let f = list[k];
            let sel = k == self.inst_field as usize;
            if sel {
                b.fill(LIST_W + 1, y, W - LIST_W - 1, FIELD_H, th.sel);
            }
            b.text16(face, LIST_W + 4, y, self.t(label(f)), if sel { th.accent } else { th.dim });
            let mut s = Buf::<32>::new();
            self.field_value(song, f, &mut s);
            let x = W - 4 - 6 * s.len() as i32;
            b.text6(x.max(LIST_W + 110), y + 4, s.as_str(), if sel { th.cursor } else { th.fg });
        }
        // Graph: macro editor or envelope.
        if !b.touches(GRAPH_Y, GRAPH_H + 12) {
            return;
        }
        let gx = LIST_W + 6;
        let gw = W - gx - 6;
        b.fill(gx, GRAPH_Y, gw, GRAPH_H, th.panel);
        b.frame(gx, GRAPH_Y, gw, GRAPH_H, th.line);
        let inst = &song.instruments[self.inst as usize];
        let field = list[(self.inst_field as usize).min(n - 1)];
        if field == Macro || self.macro_edit {
            self.paint_macro(inst, b, gx, gw);
        } else {
            let env = if matches!(field, ModA | ModD | ModS | ModR) { inst.fm.mod_env } else { inst.adsr };
            paint_adsr(b, env, gx, gw, th.vol, th.dim);
        }
    }

    fn paint_macro(&self, inst: &Instrument, b: &mut Band, gx: i32, gw: i32) {
        let th = self.theme();
        let k = self.macro_kind as usize;
        let m = &inst.macros[k];
        let (lo, hi) = macro_range(self.macro_kind);
        let signed = macro_signed(self.macro_kind);
        let step = (gw - 4) / MACRO_LEN as i32;
        let h = GRAPH_H - 14;
        let base_y = GRAPH_Y + 2;
        let zero = if lo < 0 { base_y + h / 2 } else { base_y + h };
        b.hline(gx + 1, zero, gw - 2, th.line);
        for p in 0..MACRO_LEN {
            let x = gx + 2 + p as i32 * step;
            if p as u8 >= m.len {
                b.fill(x, base_y + h - 1, step - 1, 1, th.line);
                continue;
            }
            let v = if signed { m.values[p] as i8 as i32 } else { m.values[p] as i32 };
            let y = base_y + h - ((v - lo) * h / (hi - lo).max(1));
            let (y0, y1) = if y < zero { (y, zero) } else { (zero, y + 1) };
            let c = if self.macro_edit && p as u8 == self.macro_pos { th.cursor } else { th.accent };
            b.fill(x, y0, step - 1, (y1 - y0).max(1), c);
            if m.loop_start == p as u8 {
                b.text6(x, GRAPH_Y + GRAPH_H - 10, "L", th.ok);
            }
            if m.release == p as u8 {
                b.text6(x, GRAPH_Y + GRAPH_H - 10, "R", th.warn);
            }
        }
        if self.macro_edit {
            let mut s = Buf::<16>::new();
            let v = m.values[self.macro_pos as usize];
            s.hex2(self.macro_pos).push(b':');
            if signed {
                s.signed(v as i8 as i32);
            } else {
                s.num(v as u32);
            }
            b.text6(gx + gw - 6 * s.len() as i32 - 3, GRAPH_Y + 3, s.as_str(), th.cursor);
        }
    }
}

/// ADSR shape over a fixed 2-second window plus release.
fn paint_adsr(b: &mut Band, env: littletracker_engine::Adsr, gx: i32, gw: i32, c: u16, dim: u16) {
    let ms = |v: u8| littletracker_engine::tables::ENV_MS[v as usize] as i32;
    let total = (ms(env.attack) + ms(env.decay) + 400 + ms(env.release)).max(1);
    let w = gw - 8;
    let h = GRAPH_H - 10;
    let y0 = GRAPH_Y + 5;
    let px = |t: i32| gx + 4 + (t as i64 * w as i64 / total as i64) as i32;
    let level = |l: i32| y0 + h - l * h / 127;
    let sus = env.sustain as i32;
    let t1 = ms(env.attack);
    let t2 = t1 + ms(env.decay);
    let t3 = t2 + 400;
    let t4 = t3 + ms(env.release);
    b.line(px(0), level(0), px(t1), level(127), c);
    b.line(px(t1), level(127), px(t2), level(sus), c);
    b.line(px(t2), level(sus), px(t3), level(sus), c);
    b.line(px(t3), level(sus), px(t4), level(0), c);
    b.vline(px(t3), y0, h, dim);
}
