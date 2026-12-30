//! Song screen: the order matrix (pattern id per channel and position) and
//! song-wide settings, with pool and sample-bank usage.
use crate::app::Studio;
use crate::font::Face;
use crate::fmt::Buf;
use crate::gfx::{Band, W};
use crate::i18n::S;
use crate::input::{hex_digit, Key, KeyEvent};
use littletracker_engine::song::{Song, MAX_CHANNELS, MAX_ORDERS, NO_LOOP, NO_PATTERN, SAMPLE_BANK};

const GRID_Y: i32 = 30;
const ROW_H: i32 = 9;
const VISIBLE: i32 = 29;
const COL_W: i32 = 22;
const PANEL_X: i32 = 198;

const FIELDS: [S; 8] = [S::Title, S::Author, S::Channels, S::Rows, S::Speed, S::Tempo, S::LoopTo, S::Volume];

impl Studio {
    fn order_top(&self, song: &Song) -> i32 {
        let len = song.info.order_len as i32;
        if len <= VISIBLE {
            0
        } else {
            (self.song_row as i32 - VISIBLE / 2).clamp(0, len - VISIBLE)
        }
    }

    fn set_order_id(&mut self, song: &mut Song, id: u8) {
        let (r, c) = (self.song_row, self.song_ch);
        if song.orders[r as usize][c as usize] != id {
            self.undo.order(song, r, c);
            song.orders[r as usize][c as usize] = id;
            self.modified = true;
        }
    }

    fn insert_order(&mut self, song: &mut Song, delete: bool) {
        let len = song.info.order_len as usize;
        let at = self.song_row as usize;
        self.undo.begin();
        self.undo.info(song);
        if delete {
            if len <= 1 {
                self.undo.end();
                return;
            }
            for p in at..len - 1 {
                for c in 0..MAX_CHANNELS {
                    self.undo.order(song, p as u8, c as u8);
                    song.orders[p][c] = song.orders[p + 1][c];
                }
            }
            song.info.order_len -= 1;
            self.song_row = self.song_row.min(song.info.order_len - 1);
        } else {
            if len >= MAX_ORDERS {
                self.undo.end();
                return;
            }
            for p in (at + 1..=len).rev() {
                for c in 0..MAX_CHANNELS {
                    self.undo.order(song, p as u8, c as u8);
                    song.orders[p][c] = song.orders[p - 1][c];
                }
            }
            song.info.order_len += 1;
        }
        if song.info.loop_order != NO_LOOP && song.info.loop_order >= song.info.order_len {
            song.info.loop_order = 0;
        }
        self.undo.end();
        self.modified = true;
    }

    fn adjust_info(&mut self, song: &mut Song, field: u8, delta: i32) {
        let mut info = song.info;
        match field {
            2 => info.channels = (info.channels as i32 + delta).clamp(1, MAX_CHANNELS as i32) as u8,
            3 => {
                const ROWS: [u8; 4] = [16, 32, 64, 128];
                let i = ROWS.iter().position(|&r| r >= info.rows).unwrap_or(2) as i32;
                let rows = ROWS[(i + delta).clamp(0, 3) as usize];
                if rows != info.rows {
                    if song.set_rows(rows).is_err() {
                        self.warn(S::PoolFull);
                    } else {
                        // Re-laying out the pool cannot be undone cell by cell.
                        self.undo.clear();
                        self.modified = true;
                        self.cur.row = self.cur.row.min(rows - 1);
                    }
                }
                return;
            }
            4 => info.speed = (info.speed as i32 + delta).clamp(1, 31) as u8,
            5 => info.bpm = (info.bpm as i32 + delta).clamp(32, 255) as u8,
            6 => {
                let v = if info.loop_order == NO_LOOP { info.order_len as i32 } else { info.loop_order as i32 };
                let v = (v + delta).clamp(0, info.order_len as i32);
                info.loop_order = if v == info.order_len as i32 { NO_LOOP } else { v as u8 };
            }
            7 => info.volume = (info.volume as i32 + delta).clamp(0, 64) as u8,
            _ => return,
        }
        if info != song.info {
            self.undo.info(song);
            song.info = info;
            self.modified = true;
        }
        self.cur.ch = self.cur.ch.min(song.info.channels - 1);
    }

    pub fn key_song(&mut self, song: &mut Song, ev: KeyEvent) {
        let len = song.info.order_len;
        let chans = song.info.channels;
        if ev.key == Key::Tab {
            self.song_side = !self.song_side;
            return;
        }
        if self.song_side {
            match ev.key {
                Key::Up => self.song_field = self.song_field.saturating_sub(1),
                Key::Down => self.song_field = (self.song_field + 1).min(FIELDS.len() as u8 - 1),
                Key::Left | Key::Right => {
                    let d = if ev.key == Key::Right { 1 } else { -1 } * if ev.shift { 10 } else { 1 };
                    self.adjust_info(song, self.song_field, d);
                }
                Key::Enter if self.song_field < 2 => self.text_edit = Some(self.song_field),
                Key::Enter => self.toggle_play(song, false),
                _ => {}
            }
            return;
        }
        match ev.key {
            Key::Up => self.song_row = self.song_row.saturating_sub(1),
            Key::Down => self.song_row = (self.song_row + 1).min(len - 1),
            Key::PageUp => self.song_row = self.song_row.saturating_sub(16),
            Key::PageDown => self.song_row = (self.song_row + 16).min(len - 1),
            Key::Left => self.song_ch = self.song_ch.saturating_sub(1),
            Key::Right => self.song_ch = (self.song_ch + 1).min(chans - 1),
            Key::Enter => {
                self.cur.order = self.song_row;
                self.toggle_play(song, false);
            }
            Key::Char('i') if ev.ctrl => self.insert_order(song, false),
            Key::Char('d') if ev.ctrl => self.insert_order(song, true),
            Key::Char('+') | Key::Char('=') => {
                let id = song.orders[self.song_row as usize][self.song_ch as usize];
                let next = if id == NO_PATTERN { 0 } else { (id + 1).min(NO_PATTERN - 1) };
                self.set_order_id(song, next);
            }
            Key::Char('-') => {
                let id = song.orders[self.song_row as usize][self.song_ch as usize];
                let next = if id == NO_PATTERN || id == 0 { NO_PATTERN } else { id - 1 };
                self.set_order_id(song, next);
            }
            Key::Char('.') | Key::Delete | Key::Backspace => self.set_order_id(song, NO_PATTERN),
            Key::Char(c) if !ev.ctrl => {
                if let Some(d) = hex_digit(c) {
                    let id = song.orders[self.song_row as usize][self.song_ch as usize];
                    let base = if id == NO_PATTERN { 0 } else { id };
                    let v = ((base << 4) | d).min(NO_PATTERN - 1);
                    self.set_order_id(song, v);
                }
            }
            _ => {}
        }
        self.cur.order = self.song_row;
        self.cur.ch = self.song_ch.min(chans - 1);
    }

    pub fn paint_song(&self, song: &Song, face: &Face<'_>, b: &mut Band) {
        let th = self.theme();
        let info = song.info;
        let chans = info.channels as i32;
        // Order grid header.
        if b.touches(18, 10) {
            b.fill(0, 18, PANEL_X - 2, 10, th.panel);
            b.text6(2, 19, "ORD", th.dim);
            for c in 0..chans {
                let mut s = Buf::<4>::new();
                s.num(c as u32 + 1);
                b.text6(22 + c * COL_W + 4, 19, s.as_str(), if c == self.song_ch as i32 { th.accent } else { th.fg });
            }
        }
        let top = self.order_top(song);
        let play = self.player.position();
        for v in 0..VISIBLE {
            let pos = top + v;
            if pos >= info.order_len as i32 {
                break;
            }
            let y = GRID_Y + v * ROW_H;
            if !b.touches(y, ROW_H) {
                continue;
            }
            let p8 = pos as u8;
            let bg = if self.player.playing && play.order == p8 {
                th.play
            } else if p8 == self.song_row {
                th.panel
            } else {
                th.bg
            };
            b.fill(0, y, PANEL_X - 2, ROW_H, bg);
            let mut s = Buf::<4>::new();
            s.hex2(p8);
            let loop_mark = info.loop_order == p8;
            b.text6(2, y + 1, s.as_str(), if loop_mark { th.cursor } else { th.dim });
            if loop_mark {
                b.text6(14, y + 1, "<", th.cursor);
            }
            for c in 0..chans {
                let id = song.orders[pos as usize][c as usize];
                let mut s = Buf::<4>::new();
                if id == NO_PATTERN {
                    s.str("--");
                } else {
                    s.hex2(id);
                }
                let x = 22 + c * COL_W + 2;
                let sel = !self.song_side && p8 == self.song_row && c == self.song_ch as i32;
                if sel {
                    b.fill(x - 2, y, 16, ROW_H, th.cursor);
                    b.text6(x, y + 1, s.as_str(), th.cursor_fg);
                } else {
                    b.text6(x, y + 1, s.as_str(), if id == NO_PATTERN { th.line } else { th.fg });
                }
            }
        }
        // Settings panel.
        b.fill(PANEL_X, 18, W - PANEL_X, 284, th.panel);
        b.vline(PANEL_X, 18, 284, th.line);
        for (i, f) in FIELDS.iter().enumerate() {
            let y = 20 + i as i32 * 30;
            if !b.touches(y, 30) {
                continue;
            }
            let sel = self.song_side && self.song_field as usize == i;
            if sel {
                b.fill(PANEL_X + 1, y - 1, W - PANEL_X - 1, 29, th.sel);
            }
            b.text16(face, PANEL_X + 4, y, self.t(*f), if sel { th.accent } else { th.dim });
            let mut s = Buf::<32>::new();
            match i {
                0 => {
                    s.str(song.title());
                }
                1 => {
                    s.str(song.author());
                }
                2 => {
                    s.num(info.channels as u32);
                }
                3 => {
                    s.num(info.rows as u32);
                }
                4 => {
                    s.num(info.speed as u32);
                }
                5 => {
                    s.num(info.bpm as u32).str(" BPM");
                }
                6 => {
                    if info.loop_order == NO_LOOP {
                        s.str("--");
                    } else {
                        s.hex2(info.loop_order);
                    }
                }
                _ => {
                    s.num(info.volume as u32);
                }
            }
            let editing = self.text_edit == Some(i as u8);
            if editing {
                s.push(b'_');
            }
            let text = s.as_str();
            let max = ((W - PANEL_X - 8) / 6) as usize;
            let shown = if text.len() > max { &text[text.len() - max..] } else { text };
            b.text6(PANEL_X + 6, y + 17, shown, if editing { th.cursor } else { th.fg });
        }
        // Usage bars and length estimate.
        let y = 262;
        if b.touches(y, 40) {
            let bars = [(song.used_patterns() as u32, song.pool_slots() as u32), (song.bank_used, SAMPLE_BANK as u32)];
            for (k, (used, total)) in bars.iter().enumerate() {
                let yy = y + k as i32 * 13;
                b.text6(PANEL_X + 4, yy, if k == 0 { "PAT" } else { "SMP" }, th.dim);
                let w = W - PANEL_X - 32;
                b.frame(PANEL_X + 26, yy, w, 8, th.line);
                let fill = ((*used as u64 * (w - 2) as u64) / (*total).max(1) as u64) as i32;
                b.fill(PANEL_X + 27, yy + 1, fill, 6, if *used * 10 > *total * 9 { th.warn } else { th.vol });
            }
            // Straight-through length (ignores tempo effects and jumps).
            let ticks = info.order_len as u32 * info.rows as u32 * info.speed as u32;
            let secs = ticks * 5 / (2 * info.bpm.max(32) as u32);
            let mut s = Buf::<16>::new();
            s.str("~").num(secs / 60).push(b':');
            if secs % 60 < 10 {
                s.push(b'0');
            }
            s.num(secs % 60);
            b.text6(PANEL_X + 4, y + 28, s.as_str(), th.fg);
        }
    }
}
