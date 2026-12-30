//! Settings and help.
use crate::app::{PatternView, Studio};
use crate::font::Face;
use crate::gfx::{Band, W};
use crate::i18n::{help, S};
use crate::input::{Key, KeyEvent};
use littletracker_engine::song::Song;

/// x of the help text column (keys go left of it).
pub const HELP_TEXT_X: i32 = 124;

const ITEMS: [S; 6] = [S::Language, S::Theme, S::Quality, S::Follow, S::View, S::Octave];

impl Studio {
    pub fn key_settings(&mut self, song: &mut Song, ev: KeyEvent) {
        let _ = song;
        match ev.key {
            Key::Up => self.set_sel = self.set_sel.saturating_sub(1),
            Key::Down => self.set_sel = (self.set_sel + 1).min(ITEMS.len() as u8 - 1),
            Key::Left | Key::Right | Key::Enter => {
                let fwd = ev.key != Key::Left;
                let s = &mut self.settings;
                match self.set_sel {
                    0 => s.lang = if fwd { s.lang.next() } else { s.lang.next().next() },
                    1 => s.dark = !s.dark,
                    2 => s.high_quality = !s.high_quality,
                    3 => s.follow = !s.follow,
                    4 => {
                        let order = [PatternView::Four, PatternView::Eight, PatternView::Two];
                        let i = order.iter().position(|v| *v == s.view).unwrap_or(0);
                        s.view = order[(i + if fwd { 1 } else { 2 }) % 3];
                    }
                    _ => s.octave = if fwd { (s.octave + 1).min(8) } else { s.octave.saturating_sub(1) },
                }
                self.settings_changed = true;
            }
            _ => {}
        }
    }

    pub fn paint_settings(&self, song: &Song, face: &Face<'_>, b: &mut Band) {
        let _ = song;
        let th = self.theme();
        let l = self.lang();
        for (i, item) in ITEMS.iter().enumerate() {
            let y = 24 + i as i32 * 26;
            if !b.touches(y, 26) {
                continue;
            }
            let sel = i == self.set_sel as usize;
            b.fill(4, y, W - 8, 24, if sel { th.sel } else { th.panel });
            b.text16(face, 10, y + 4, item.get(l), if sel { th.accent } else { th.fg });
            let s = &self.settings;
            let mut tmp = crate::fmt::Buf::<8>::new();
            let value: &str = match i {
                0 => s.lang.name(),
                1 => if s.dark { S::Dark.get(l) } else { S::Light.get(l) },
                2 => if s.high_quality { S::High.get(l) } else { S::Low.get(l) },
                3 => if s.follow { S::On.get(l) } else { S::Off.get(l) },
                4 => match s.view {
                    PatternView::Four => S::View4.get(l),
                    PatternView::Eight => S::View8.get(l),
                    PatternView::Two => S::View2.get(l),
                },
                _ => {
                    tmp.num(s.octave as u32);
                    tmp.as_str()
                }
            };
            let w = face.width(value);
            b.text16(face, W - 14 - w, y + 4, value, if sel { th.cursor } else { th.fg });
        }
        // Version and engine facts.
        let y = 24 + ITEMS.len() as i32 * 26 + 10;
        if b.touches(y, 60) {
            b.text6(8, y, concat!("LittleTracker ", env!("CARGO_PKG_VERSION")), th.dim);
            let mut s = crate::fmt::Buf::<48>::new();
            s.str("rate ").num(self.player.engine.rate()).str(" Hz  voices 8+4");
            b.text6(8, y + 12, s.as_str(), th.dim);
            b.text6(8, y + 24, "PSG / Wavetable / FM-2op / PCM", th.dim);
        }
    }

    pub fn key_help(&mut self, ev: KeyEvent) {
        let n = help(self.lang()).len() as u8;
        match ev.key {
            Key::Up => self.help_top = self.help_top.saturating_sub(1),
            Key::Down => self.help_top = (self.help_top + 1).min(n.saturating_sub(1)),
            Key::PageUp => self.help_top = self.help_top.saturating_sub(10),
            Key::PageDown => self.help_top = (self.help_top + 10).min(n.saturating_sub(1)),
            _ => {}
        }
    }

    pub fn paint_help(&self, face: &Face<'_>, b: &mut Band) {
        let th = self.theme();
        let rows = help(self.lang());
        let mut y = 20;
        for (keys, what) in rows.iter().skip(self.help_top as usize) {
            if y > 288 {
                break;
            }
            if keys.is_empty() {
                if b.touches(y, 16) {
                    b.text16(face, 6, y, what, th.accent);
                }
                y += 16;
                continue;
            }
            let kw = face.width(keys);
            if b.touches(y, 32) {
                b.text16(face, 8, y, keys, th.cursor);
            }
            // A long key combination puts its description on the next line.
            if kw + 8 + 6 > HELP_TEXT_X {
                y += 16;
            }
            if b.touches(y, 16) {
                b.text16(face, HELP_TEXT_X, y, what, th.fg);
            }
            y += 16;
        }
    }
}
