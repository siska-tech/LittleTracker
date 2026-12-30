//! File browser: songs on internal storage (read/write) and on the SD
//! card (read-only), save / save as / export / new.
use crate::app::{Job, Studio};
use crate::font::Face;
use crate::fmt::Buf;
use crate::gfx::{Band, W};
use crate::i18n::S;
use crate::input::{Key, KeyEvent};
use littletracker_engine::song::Song;

const LIST_Y: i32 = 40;
const ROW_H: i32 = 12;
const VISIBLE: i32 = 18;

impl Studio {
    fn start_naming(&mut self, action: u8) {
        self.naming = true;
        self.name_action = action;
        self.name = self.current_name;
        self.name_len = self.current_len;
    }

    pub fn key_file(&mut self, song: &mut Song, ev: KeyEvent) {
        let n = self.file_count;
        match ev.key {
            Key::Up => self.file_sel = self.file_sel.saturating_sub(1),
            Key::Down if n > 0 => self.file_sel = (self.file_sel + 1).min(n - 1),
            Key::Enter if n > 0 => {
                if self.modified && self.discard_armed == 0 {
                    self.discard_armed = self.now.max(1);
                    self.warn(S::Unsaved);
                    return;
                }
                self.discard_armed = 0;
                self.stop();
                self.job = Some(Job::Load { index: self.file_sel });
                self.busy = true;
            }
            Key::Char('s') => self.start_naming(0),
            Key::Char('g') => self.start_naming(1),
            Key::Char('w') => self.start_naming(2),
            Key::Char('r') => {
                self.listed = false;
                self.job = Some(Job::List);
            }
            Key::Char('n') => {
                if self.modified && self.discard_armed == 0 {
                    self.discard_armed = self.now.max(1);
                    self.warn(S::Unsaved);
                    return;
                }
                self.discard_armed = 0;
                self.new_song(song);
                self.say(S::NewSong);
            }
            _ => self.discard_armed = 0,
        }
    }

    pub fn paint_file(&self, song: &Song, face: &Face<'_>, b: &mut Band) {
        let th = self.theme();
        // Current song line.
        if b.touches(18, 20) {
            b.fill(0, 18, W, 20, th.panel);
            let mut s = Buf::<40>::new();
            s.bytes(&self.current_name[..self.current_len as usize]).str(".LTR  ").str(song.title());
            if self.modified {
                s.str(" *");
            }
            b.text6(4, 24, s.as_str(), th.fg);
        }
        if self.naming {
            if b.touches(120, 60) {
                b.fill(30, 120, W - 60, 56, th.panel);
                b.frame(30, 120, W - 60, 56, th.accent);
                let title = match self.name_action {
                    0 => S::SaveAs,
                    1 => S::ExportLtm1,
                    _ => S::ExportWav,
                };
                b.text16(face, 38, 124, self.t(title), th.accent);
                let mut s = Buf::<20>::new();
                s.bytes(&self.name[..self.name_len as usize]).push(b'_');
                s.str(match self.name_action {
                    0 => " .LTR",
                    1 => " .LTM",
                    _ => " .WAV",
                });
                b.text6(40, 150, s.as_str(), th.fg);
                b.text16(face, 38, 158, self.t(S::EnterName), th.dim);
            }
            return;
        }
        if !self.listed {
            if b.touches(LIST_Y, 16) {
                b.text16(face, 8, LIST_Y, self.t(S::Working), th.dim);
            }
            return;
        }
        if self.file_count == 0 {
            if b.touches(LIST_Y, 16) {
                b.text16(face, 8, LIST_Y, self.t(S::NoFiles), th.dim);
            }
            return;
        }
        let top = (self.file_sel as i32 - VISIBLE / 2).clamp(0, (self.file_count as i32 - VISIBLE).max(0));
        for v in 0..VISIBLE {
            let k = top + v;
            if k >= self.file_count as i32 {
                break;
            }
            let y = LIST_Y + v * ROW_H;
            if !b.touches(y, ROW_H) {
                continue;
            }
            let f = &self.files[k as usize];
            let sel = k == self.file_sel as i32;
            if sel {
                b.fill(0, y, W, ROW_H, th.sel);
            }
            b.text6(4, y + 2, if f.sd { "SD" } else { "IN" }, if f.sd { th.inst } else { th.vol });
            b.text6(22, y + 2, f.name(), if sel { th.accent } else { th.fg });
            let mut s = Buf::<12>::new();
            s.num((f.size + 1023) / 1024).str(" KB");
            b.text6(W - 4 - 6 * s.len() as i32, y + 2, s.as_str(), th.dim);
        }
        if b.touches(LIST_Y + VISIBLE * ROW_H + 2, 12) {
            b.text6(4, LIST_Y + VISIBLE * ROW_H + 4, "IN=/data/ltracker  SD=/sd/ltracker (ro)", th.dim);
        }
    }
}
