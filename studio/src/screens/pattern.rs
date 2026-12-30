//! Pattern editor: per-channel columns of note / instrument / volume /
//! effects, block selection, clipboard, transpose, row insert/delete,
//! QWERTY note entry with preview.
use crate::app::{Block, Field, PatternView, Studio};
use crate::font::Face;
use crate::fmt::Buf;
use crate::gfx::{Band, W};
use crate::i18n::S;
use crate::input::{hex_digit, Key, KeyEvent};
use littletracker_engine::song::{Cell, Fx, Song, NOTE_CUT, NOTE_OFF, NO_PATTERN};

pub const HEAD_Y: i32 = 17;
pub const ROWS_Y: i32 = 28;
pub const ROW_H: i32 = 9;
pub const VISIBLE: i32 = 29;
pub const INFO_Y: i32 = 292;
const ROWNUM_W: i32 = 16;

/// Column geometry of a view: channels shown, channel width, field x offsets.
pub struct Layout {
    pub chans: usize,
    pub width: i32,
    pub fields: &'static [(Field, i32)],
}

const F4: &[(Field, i32)] = &[
    (Field::Note, 2),
    (Field::InstHi, 23),
    (Field::InstLo, 29),
    (Field::VolHi, 38),
    (Field::VolLo, 44),
    (Field::Fx1Cmd, 53),
    (Field::Fx1Hi, 59),
    (Field::Fx1Lo, 65),
];
const F8: &[(Field, i32)] = &[(Field::Note, 1), (Field::InstHi, 21), (Field::InstLo, 27)];
const F2: &[(Field, i32)] = &[
    (Field::Note, 6),
    (Field::InstHi, 30),
    (Field::InstLo, 36),
    (Field::VolHi, 48),
    (Field::VolLo, 54),
    (Field::Fx1Cmd, 66),
    (Field::Fx1Hi, 72),
    (Field::Fx1Lo, 78),
    (Field::Fx2Cmd, 92),
    (Field::Fx2Hi, 98),
    (Field::Fx2Lo, 104),
];

pub fn layout(v: PatternView) -> Layout {
    match v {
        PatternView::Four => Layout { chans: 4, width: 76, fields: F4 },
        PatternView::Eight => Layout { chans: 8, width: 38, fields: F8 },
        PatternView::Two => Layout { chans: 2, width: 152, fields: F2 },
    }
}

fn field_text(c: &Cell, f: Field, out: &mut Buf<4>) -> bool {
    out.clear();
    let fx = |i: usize| c.fx[i];
    match f {
        Field::Note => {
            if c.note == 0 {
                out.str("---");
                return false;
            }
            out.bytes(&littletracker_engine::note_name(c.note));
        }
        Field::InstHi | Field::InstLo => {
            if c.inst == 0 {
                out.push(b'.');
                return false;
            }
            let v = c.inst;
            out.hex1(if f == Field::InstHi { v >> 4 } else { v });
        }
        Field::VolHi | Field::VolLo => {
            if c.vol == 0 {
                out.push(b'.');
                return false;
            }
            let v = c.vol - 1;
            out.hex1(if f == Field::VolHi { v >> 4 } else { v });
        }
        Field::Fx1Cmd | Field::Fx2Cmd => {
            let e = fx(if f == Field::Fx1Cmd { 0 } else { 1 });
            if e.is_none() {
                out.push(b'.');
                return false;
            }
            out.push(e.cmd);
        }
        Field::Fx1Hi | Field::Fx1Lo | Field::Fx2Hi | Field::Fx2Lo => {
            let e = fx(if matches!(f, Field::Fx1Hi | Field::Fx1Lo) { 0 } else { 1 });
            if e.is_none() {
                out.push(b'.');
                return false;
            }
            out.hex1(if matches!(f, Field::Fx1Hi | Field::Fx2Hi) { e.param >> 4 } else { e.param });
        }
    }
    true
}

impl Studio {
    pub fn first_channel(&self, song: &Song) -> usize {
        let l = layout(self.settings.view);
        let chans = song.info.channels as usize;
        if chans <= l.chans {
            return 0;
        }
        let c = self.cur.ch as usize;
        (c + 1).saturating_sub(l.chans).min(chans - l.chans)
    }

    pub fn top_row(&self, song: &Song) -> i32 {
        let rows = song.info.rows as i32;
        if rows <= VISIBLE {
            return 0;
        }
        (self.cur.row as i32 - VISIBLE / 2).clamp(0, rows - VISIBLE)
    }

    fn visible_fields(&self) -> &'static [(Field, i32)] {
        layout(self.settings.view).fields
    }

    fn clamp_field(&mut self) {
        let fields = self.visible_fields();
        if !fields.iter().any(|(f, _)| *f == self.cur.field) {
            self.cur.field = fields[fields.len() - 1].0.min(self.cur.field);
            if !fields.iter().any(|(f, _)| *f == self.cur.field) {
                self.cur.field = Field::Note;
            }
        }
    }

    fn move_field(&mut self, song: &Song, right: bool) {
        let fields = self.visible_fields();
        let i = fields.iter().position(|(f, _)| *f == self.cur.field).unwrap_or(0);
        let chans = song.info.channels;
        if right {
            if i + 1 < fields.len() {
                self.cur.field = fields[i + 1].0;
            } else if self.cur.ch + 1 < chans {
                self.cur.ch += 1;
                self.cur.field = fields[0].0;
            }
        } else if i > 0 {
            self.cur.field = fields[i - 1].0;
        } else if self.cur.ch > 0 {
            self.cur.ch -= 1;
            self.cur.field = fields[fields.len() - 1].0;
        }
    }

    fn advance_row(&mut self, song: &Song) {
        let rows = song.info.rows;
        self.cur.row = ((self.cur.row as u16 + self.settings.step as u16) % rows as u16) as u8;
    }

    fn extend_block(&mut self) {
        let (ach, arow) = *self.anchor.get_or_insert((self.cur.ch, self.cur.row));
        self.block = Some(Block {
            ch0: ach.min(self.cur.ch),
            ch1: ach.max(self.cur.ch),
            row0: arow.min(self.cur.row),
            row1: arow.max(self.cur.row),
        });
    }

    /// Block under edit: the selection, else the cursor cell.
    fn target(&self) -> Block {
        self.block.unwrap_or(Block { ch0: self.cur.ch, ch1: self.cur.ch, row0: self.cur.row, row1: self.cur.row })
    }

    fn for_block(&mut self, song: &mut Song, mut f: impl FnMut(Cell) -> Cell) {
        let b = self.target();
        self.undo.begin();
        for ch in b.ch0..=b.ch1 {
            let pat = song.orders[self.cur.order as usize][ch as usize];
            if pat == NO_PATTERN {
                continue;
            }
            for row in b.row0..=b.row1.min(song.info.rows - 1) {
                let old = Self::cell_at(song, pat, row);
                let new = f(old);
                if new != old {
                    self.write_cell(song, pat, row, new);
                }
            }
        }
        self.undo.end();
    }

    fn copy_block(&mut self, song: &Song) {
        let b = self.target();
        let whole = self.clip.shape(b.ch1 - b.ch0 + 1, b.row1 - b.row0 + 1);
        for ch in 0..self.clip.chans {
            let pat = song.orders[self.cur.order as usize][(b.ch0 + ch) as usize];
            for r in 0..self.clip.rows {
                self.clip.set(ch as usize, r as usize, Self::cell_at(song, pat, b.row0 + r));
            }
        }
        if whole {
            self.say(S::Copied);
        } else {
            self.warn(S::ClipCut);
        }
    }

    fn paste(&mut self, song: &mut Song) {
        if self.clip.is_empty() {
            return;
        }
        self.undo.begin();
        let chans = song.info.channels;
        for ch in 0..self.clip.chans {
            let dst_ch = self.cur.ch + ch;
            if dst_ch >= chans {
                break;
            }
            let saved = self.cur.ch;
            self.cur.ch = dst_ch;
            let pat = self.ensure_pattern(song);
            self.cur.ch = saved;
            let Some(pat) = pat else { break };
            for r in 0..self.clip.rows {
                let row = self.cur.row as u16 + r as u16;
                if row >= song.info.rows as u16 {
                    break;
                }
                let c = self.clip.get(ch as usize, r as usize);
                self.write_cell(song, pat, row as u8, c);
            }
        }
        self.undo.end();
        self.say(S::Pasted);
    }

    fn shift_rows(&mut self, song: &mut Song, insert: bool) {
        let Some(pat) = song.orders[self.cur.order as usize].get(self.cur.ch as usize).copied() else { return };
        if pat == NO_PATTERN {
            return;
        }
        let rows = song.info.rows;
        self.undo.begin();
        if insert {
            for row in (self.cur.row + 1..rows).rev() {
                let c = Self::cell_at(song, pat, row - 1);
                self.write_cell(song, pat, row, c);
            }
            self.write_cell(song, pat, self.cur.row, Cell::EMPTY);
        } else {
            for row in self.cur.row..rows - 1 {
                let c = Self::cell_at(song, pat, row + 1);
                self.write_cell(song, pat, row, c);
            }
            self.write_cell(song, pat, rows - 1, Cell::EMPTY);
        }
        self.undo.end();
    }

    fn set_field_digit(&mut self, song: &mut Song, d: u8, cmd_char: Option<u8>) {
        let Some(pat) = self.ensure_pattern(song) else { return };
        let mut c = Self::cell_at(song, pat, self.cur.row);
        let nib = |v: u8, hi: bool| if hi { (v & 0x0f) | (d << 4) } else { (v & 0xf0) | d };
        let f = self.cur.field;
        match f {
            Field::InstHi | Field::InstLo => {
                let v = nib(c.inst, f == Field::InstHi);
                c.inst = v.min(littletracker_engine::song::MAX_INSTRUMENTS as u8);
            }
            Field::VolHi | Field::VolLo => {
                let cur = if c.vol == 0 { 0 } else { c.vol - 1 };
                c.vol = nib(cur, f == Field::VolHi).min(64) + 1;
            }
            Field::Fx1Cmd | Field::Fx2Cmd => {
                let i = if f == Field::Fx1Cmd { 0 } else { 1 };
                c.fx[i].cmd = cmd_char.unwrap_or(b'0');
            }
            Field::Fx1Hi | Field::Fx1Lo | Field::Fx2Hi | Field::Fx2Lo => {
                let i = if matches!(f, Field::Fx1Hi | Field::Fx1Lo) { 0 } else { 1 };
                if c.fx[i].cmd == 0 {
                    c.fx[i].cmd = b'0';
                }
                c.fx[i].param = nib(c.fx[i].param, matches!(f, Field::Fx1Hi | Field::Fx2Hi));
            }
            Field::Note => return,
        }
        self.write_cell(song, pat, self.cur.row, c);
        // Low digit completes the value: move on like the note column.
        if matches!(f, Field::InstLo | Field::VolLo | Field::Fx1Lo | Field::Fx2Lo) {
            self.advance_row(song);
            self.cur.field = match f {
                Field::InstLo => Field::InstHi,
                Field::VolLo => Field::VolHi,
                Field::Fx1Lo => Field::Fx1Cmd,
                _ => Field::Fx2Cmd,
            };
        } else {
            self.move_field(song, true);
        }
    }

    fn clear_field(&mut self, song: &mut Song, whole: bool) {
        if whole || self.block.is_some() {
            self.for_block(song, |_| Cell::EMPTY);
            return;
        }
        let pat = self.cur_pattern(song);
        if pat == NO_PATTERN {
            return;
        }
        let mut c = Self::cell_at(song, pat, self.cur.row);
        match self.cur.field {
            Field::Note => {
                c.note = 0;
                c.inst = 0;
                c.vol = 0;
            }
            Field::InstHi | Field::InstLo => c.inst = 0,
            Field::VolHi | Field::VolLo => c.vol = 0,
            Field::Fx1Cmd | Field::Fx1Hi | Field::Fx1Lo => c.fx[0] = Fx::NONE,
            _ => c.fx[1] = Fx::NONE,
        }
        self.write_cell(song, pat, self.cur.row, c);
        self.advance_row(song);
    }

    fn enter_note(&mut self, song: &mut Song, note: u8) {
        let Some(pat) = self.ensure_pattern(song) else { return };
        let mut c = Self::cell_at(song, pat, self.cur.row);
        c.note = note;
        if note != NOTE_OFF && note != NOTE_CUT {
            c.inst = self.inst + 1;
        } else {
            c.inst = 0;
            c.vol = 0;
        }
        self.write_cell(song, pat, self.cur.row, c);
        self.advance_row(song);
    }

    pub fn key_pattern(&mut self, song: &mut Song, ev: KeyEvent) {
        self.clamp_field();
        let rows = song.info.rows;
        let chans = song.info.channels;
        self.cur.ch = self.cur.ch.min(chans - 1);
        match ev.key {
            Key::Up | Key::Down if ev.ctrl => {
                let d: i32 = if ev.key == Key::Up { 1 } else { -1 } * if ev.shift { 12 } else { 1 };
                self.for_block(song, |mut c| {
                    if c.note >= 1 && c.note <= 108 {
                        c.note = (c.note as i32 + d).clamp(1, 108) as u8;
                    }
                    c
                });
                self.say(S::Transposed);
            }
            Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End => {
                let r = self.cur.row as i32;
                let n = match ev.key {
                    Key::Up => (r - 1).rem_euclid(rows as i32),
                    Key::Down => (r + 1).rem_euclid(rows as i32),
                    Key::PageUp => (r - 16).max(0),
                    Key::PageDown => (r + 16).min(rows as i32 - 1),
                    Key::Home => 0,
                    _ => rows as i32 - 1,
                };
                self.cur.row = n as u8;
                if ev.shift {
                    if self.anchor.is_none() {
                        self.anchor = Some((self.cur.ch, r as u8));
                    }
                    self.extend_block();
                } else {
                    self.anchor = None;
                }
            }
            Key::Left | Key::Right if ev.ctrl => {
                let len = song.info.order_len;
                self.cur.order = if ev.key == Key::Left {
                    self.cur.order.saturating_sub(1)
                } else {
                    (self.cur.order + 1).min(len - 1)
                };
                self.block = None;
            }
            Key::Left | Key::Right => {
                if ev.shift {
                    if self.anchor.is_none() {
                        self.anchor = Some((self.cur.ch, self.cur.row));
                    }
                    let c = self.cur.ch as i32 + if ev.key == Key::Right { 1 } else { -1 };
                    self.cur.ch = c.clamp(0, chans as i32 - 1) as u8;
                    self.extend_block();
                } else {
                    self.move_field(song, ev.key == Key::Right);
                }
            }
            Key::Tab => {
                self.block = None;
                self.anchor = None;
                let c = self.cur.ch as i32 + if ev.shift { -1 } else { 1 };
                self.cur.ch = c.rem_euclid(chans as i32) as u8;
                self.cur.field = Field::Note;
            }
            Key::Enter => self.toggle_play(song, ev.shift),
            Key::Char(' ') => {
                self.edit = !self.edit;
                self.jam_all_off();
            }
            Key::Backspace => self.clear_field(song, false),
            Key::Delete => self.clear_field(song, true),
            Key::Char('a') if ev.ctrl => {
                let full = Block { ch0: self.cur.ch, ch1: self.cur.ch, row0: 0, row1: rows - 1 };
                self.block = Some(if self.block == Some(full) { Block { ch0: 0, ch1: chans - 1, row0: 0, row1: rows - 1 } } else { full });
            }
            Key::Char('b') if ev.ctrl => self.copy_block(song),
            Key::Char('x') if ev.ctrl => {
                self.copy_block(song);
                self.for_block(song, |_| Cell::EMPTY);
                self.say(S::CutDone);
            }
            Key::Char('v') if ev.ctrl => self.paste(song),
            Key::Char('i') if ev.ctrl => self.shift_rows(song, true),
            Key::Char('d') if ev.ctrl => self.shift_rows(song, false),
            Key::Char('n') if ev.ctrl => {
                if let Some(id) = song.unused_pattern_id() {
                    self.undo.order(song, self.cur.order, self.cur.ch);
                    song.orders[self.cur.order as usize][self.cur.ch as usize] = id;
                    self.modified = true;
                    self.say(S::NewPattern);
                } else {
                    self.warn(S::PoolFull);
                }
            }
            Key::Char('p') if ev.ctrl => {
                let from = self.cur_pattern(song);
                match song.unused_pattern_id() {
                    Some(id) if from != NO_PATTERN => {
                        if song.copy_pattern(from, id).is_ok() {
                            self.undo.order(song, self.cur.order, self.cur.ch);
                            song.orders[self.cur.order as usize][self.cur.ch as usize] = id;
                            self.modified = true;
                            self.say(S::Cloned);
                        } else {
                            self.warn(S::PoolFull);
                        }
                    }
                    None => self.warn(S::PoolFull),
                    _ => {}
                }
            }
            Key::Char(c) if !ev.ctrl => {
                if self.cur.field == Field::Note {
                    if let Some(note) = self.piano_note(c) {
                        let inst = self.inst;
                        self.jam_press(song, c, note, inst);
                        if self.edit {
                            self.enter_note(song, note);
                        }
                    } else if self.edit && c == '1' {
                        self.enter_note(song, NOTE_OFF);
                    } else if self.edit && (c == 'k' || c == '\\') {
                        self.enter_note(song, NOTE_CUT);
                    }
                } else if self.edit {
                    let is_cmd = matches!(self.cur.field, Field::Fx1Cmd | Field::Fx2Cmd);
                    if is_cmd && c.is_ascii_alphanumeric() {
                        self.set_field_digit(song, 0, Some(c.to_ascii_uppercase() as u8));
                    } else if let Some(d) = hex_digit(c) {
                        self.set_field_digit(song, d, None);
                    }
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ paint

    pub fn paint_pattern(&self, song: &Song, face: &Face<'_>, b: &mut Band) {
        let th = self.theme();
        let l = layout(self.settings.view);
        let first = self.first_channel(song);
        let chans = (song.info.channels as usize - first).min(l.chans);
        let top = self.top_row(song);
        let rows = song.info.rows as i32;
        let play = self.player.position();
        let playing_here = self.player.playing && play.order == self.cur.order;
        // Channel header.
        if b.touches(HEAD_Y - 1, 11) {
            b.fill(0, HEAD_Y - 1, W, 11, th.panel);
            let mut s = Buf::<12>::new();
            s.hex2(self.cur.order);
            b.text6(1, HEAD_Y + 1, s.as_str(), th.dim);
            for k in 0..chans {
                let ch = first + k;
                let x = ROWNUM_W + k as i32 * l.width;
                let pat = song.orders[self.cur.order as usize][ch];
                let mut s = Buf::<12>::new();
                s.num(ch as u32 + 1);
                if l.chans <= 4 {
                    s.push(b' ');
                    if pat == NO_PATTERN {
                        s.str("--");
                    } else {
                        s.str("P").hex2(pat);
                    }
                }
                let muted = self.player.seq.channels[ch].muted;
                let fg = if muted { th.warn } else if ch == self.cur.ch as usize { th.accent } else { th.fg };
                b.text6(x + 2, HEAD_Y + 1, s.as_str(), fg);
                // Activity bar from the voice level.
                let lv = self.player.engine.voices[ch].loudness() >> 11;
                b.fill(x + l.width - 14, HEAD_Y + 2, (lv as i32).min(12), 5, th.vol);
                b.vline(x, HEAD_Y - 1, 11, th.line);
            }
        }
        // Rows.
        let mut fb = Buf::<4>::new();
        for vis in 0..VISIBLE.min(rows) {
            let row = top + vis;
            let y = ROWS_Y + vis * ROW_H;
            if !b.touches(y, ROW_H) {
                continue;
            }
            let row8 = row as u8;
            let is_cursor = row8 == self.cur.row;
            let is_play = playing_here && play.row == row8;
            let bg = if is_play {
                th.play
            } else if is_cursor {
                th.panel
            } else if row % 4 == 0 {
                th.beat
            } else {
                th.bg
            };
            b.fill(0, y, W, ROW_H, bg);
            let mut s = Buf::<4>::new();
            s.hex2(row8);
            b.text6(1, y + 1, s.as_str(), if row % 16 == 0 { th.accent } else { th.dim });
            for k in 0..chans {
                let ch = first + k;
                let x = ROWNUM_W + k as i32 * l.width;
                b.vline(x, y, ROW_H, th.line);
                if let Some(bl) = self.block {
                    if (bl.ch0 as usize..=bl.ch1 as usize).contains(&ch) && (bl.row0..=bl.row1).contains(&row8) {
                        b.fill(x + 1, y, l.width - 1, ROW_H, th.sel);
                    }
                }
                let pat = song.orders[self.cur.order as usize][ch];
                let cell = Self::cell_at(song, pat, row8);
                for &(f, fx) in l.fields {
                    let present = field_text(&cell, f, &mut fb);
                    let color = if !present {
                        th.line
                    } else {
                        match f {
                            Field::Note if cell.note >= NOTE_OFF => th.dim,
                            Field::Note => th.note,
                            Field::InstHi | Field::InstLo => th.inst,
                            Field::VolHi | Field::VolLo => th.vol,
                            _ => th.fx,
                        }
                    };
                    let cx = x + fx;
                    if is_cursor && ch == self.cur.ch as usize && f == self.cur.field {
                        let w = 6 * fb.len() as i32;
                        b.fill(cx - 1, y, w + 1, ROW_H, if self.edit { th.edit } else { th.cursor });
                        b.bytes6(cx, y + 1, fb.as_bytes(), th.cursor_fg);
                    } else {
                        b.bytes6(cx, y + 1, fb.as_bytes(), color);
                    }
                }
            }
        }
        // Info strip: instrument, octave, step, pattern, undo depth.
        if b.touches(INFO_Y, 10) {
            b.fill(0, INFO_Y - 1, W, 11, th.panel);
            let mut s = Buf::<56>::new();
            s.str("I").hex2(self.inst + 1).push(b' ');
            let name = &song.instruments[self.inst as usize].name;
            let end = name.iter().position(|&c| c == 0).unwrap_or(16);
            s.bytes(&name[..end]);
            b.text6(2, INFO_Y + 1, s.as_str(), th.inst);
            let mut r = Buf::<40>::new();
            r.str("O").num(self.settings.octave as u32).str(" S").num(self.settings.step as u32);
            r.str(" ").hex2(self.cur.order).push(b'/').hex2(song.info.order_len.saturating_sub(1));
            if self.modified {
                r.str(" *");
            }
            b.text6(W - 2 - 6 * r.len() as i32, INFO_Y + 1, r.as_str(), th.fg);
        }
        let _ = face;
    }
}
