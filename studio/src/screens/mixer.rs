//! Mixer: per-channel mute/solo/level, master meters and the
//! visualizations (oscilloscope, spectrum 8/16/32, piano roll).
use crate::app::Studio;
use crate::font::Face;
use crate::fmt::Buf;
use crate::gfx::{Band, W};
use crate::i18n::S;
use crate::input::{Key, KeyEvent};
use littletracker_engine::engine::SCOPE;
use littletracker_engine::song::Song;

const STRIP_Y: i32 = 20;
const STRIP_H: i32 = 104;
const VIS_Y: i32 = 140;
const VIS_H: i32 = 150;

const MODES: [S; 5] = [S::Scope, S::Spectrum, S::Spectrum, S::Spectrum, S::Roll];

impl Studio {
    pub fn key_mixer(&mut self, song: &mut Song, ev: KeyEvent) {
        let chans = song.info.channels;
        match ev.key {
            Key::Left => self.mix_ch = self.mix_ch.saturating_sub(1),
            Key::Right => self.mix_ch = (self.mix_ch + 1).min(chans - 1),
            Key::Char('m') | Key::Char(' ') => {
                let c = self.mix_ch as usize;
                self.muted[c] = !self.muted[c];
            }
            Key::Char('s') => {
                self.solo = if self.solo == Some(self.mix_ch) { None } else { Some(self.mix_ch) };
            }
            Key::Char('u') => {
                self.muted = [false; littletracker_engine::song::MAX_CHANNELS];
                self.solo = None;
            }
            Key::Char('v') | Key::Tab => self.vis_mode = (self.vis_mode + 1) % MODES.len() as u8,
            Key::Up | Key::Down => {
                let d: i32 = if ev.key == Key::Up { 2 } else { -2 };
                let v = (song.info.volume as i32 + d).clamp(0, 64) as u8;
                if v != song.info.volume {
                    self.undo.info(song);
                    song.info.volume = v;
                    self.modified = true;
                }
            }
            Key::Enter => self.toggle_play(song, false),
            _ => {}
        }
    }

    pub fn paint_mixer(&self, song: &Song, face: &Face<'_>, b: &mut Band) {
        let th = self.theme();
        let chans = song.info.channels as i32;
        let strip_w = (W - 40) / 8;
        // Channel strips.
        if b.touches(STRIP_Y, STRIP_H) {
            for c in 0..chans {
                let x = 2 + c * strip_w;
                let sel = c == self.mix_ch as i32;
                b.fill(x, STRIP_Y, strip_w - 3, STRIP_H, if sel { th.sel } else { th.panel });
                let mut s = Buf::<4>::new();
                s.num(c as u32 + 1);
                b.text6(x + 3, STRIP_Y + 2, s.as_str(), if sel { th.accent } else { th.fg });
                let muted = self.player.seq.channels[c as usize].muted;
                if self.solo == Some(c as u8) {
                    b.text6(x + strip_w - 12, STRIP_Y + 2, "S", th.cursor);
                } else if muted {
                    b.text6(x + strip_w - 12, STRIP_Y + 2, "M", th.warn);
                }
                let mh = STRIP_H - 16;
                let v = self.vis.levels[c as usize] as i32 * mh / 255;
                let pk = self.vis.level_peaks[c as usize] as i32 * mh / 255;
                let bx = x + (strip_w - 3) / 2 - 4;
                b.fill(bx, STRIP_Y + 12, 8, mh, th.bg);
                meter(b, bx, STRIP_Y + 12, 8, mh, v, th);
                if pk > 0 {
                    b.hline(bx, STRIP_Y + 12 + mh - pk, 8, th.fg);
                }
            }
            // Master.
            let mx = W - 36;
            b.fill(mx, STRIP_Y, 34, STRIP_H, th.panel);
            b.text6(mx + 2, STRIP_Y + 2, "MST", th.accent);
            let mh = STRIP_H - 16;
            for s in 0..2 {
                let bx = mx + 6 + s * 12;
                b.fill(bx, STRIP_Y + 12, 8, mh, th.bg);
                meter(b, bx, STRIP_Y + 12, 8, mh, self.vis.master[s as usize] as i32 * mh / 255, th);
                let pk = self.vis.master_peaks[s as usize] as i32 * mh / 255;
                if pk > 0 {
                    b.hline(bx, STRIP_Y + 12 + mh - pk, 8, th.fg);
                }
            }
        }
        // Visualization panel.
        if b.touches(VIS_Y - 16, 16) {
            let mut s = Buf::<24>::new();
            s.str("VOL ").num(song.info.volume as u32);
            if self.vis.limited > 0 {
                s.str("  LIM");
            }
            b.text6(W - 4 - 6 * s.len() as i32, VIS_Y - 12, s.as_str(), if self.vis.limited > 0 { th.warn } else { th.dim });
            let mode = self.t(MODES[self.vis_mode as usize]);
            b.text16(face, 4, VIS_Y - 16, mode, th.dim);
            if (1..=3).contains(&self.vis_mode) {
                let mut s = Buf::<8>::new();
                s.num(4 << self.vis_mode).str(" bands");
                b.text6(8 + face.width(mode), VIS_Y - 12, s.as_str(), th.dim);
            }
        }
        if !b.touches(VIS_Y, VIS_H) {
            return;
        }
        b.fill(2, VIS_Y, W - 4, VIS_H, th.panel);
        b.frame(2, VIS_Y, W - 4, VIS_H, th.line);
        match self.vis_mode {
            0 => self.paint_scope(b),
            1 => self.paint_spectrum(b, 8),
            2 => self.paint_spectrum(b, 16),
            3 => self.paint_spectrum(b, 32),
            _ => self.paint_piano(song, b),
        }
    }

    fn paint_scope(&self, b: &mut Band) {
        let th = self.theme();
        let e = &self.player.engine;
        let mid = VIS_Y + VIS_H / 2;
        b.hline(3, mid, W - 6, th.line);
        // Trigger on a rising zero crossing for a stable picture.
        let pos = e.scope_pos;
        let at = |i: usize| e.scope_master[(pos + i) % SCOPE] as i32;
        // Show the newest 3/4 of the buffer, stretched over the full width;
        // the trigger is searched in the oldest quarter.
        let span = W as usize - 8;
        let show = SCOPE * 3 / 4;
        let mut start = SCOPE - show;
        for i in 1..=SCOPE - show {
            if at(i - 1) < 0 && at(i) >= 0 {
                start = i;
                break;
            }
        }
        let scale = VIS_H / 2 - 4;
        let mut last = mid;
        for x in 0..span {
            let v = at(start + x * show / span);
            let y = mid - v * scale / 32768;
            let (a, c) = if y < last { (y, last) } else { (last, y) };
            b.vline(4 + x as i32, a, (c - a).max(1), th.accent);
            last = y;
        }
    }

    fn paint_spectrum(&self, b: &mut Band, n: usize) {
        let th = self.theme();
        let w = (W - 10) / n as i32;
        let h = VIS_H - 8;
        for i in 0..n {
            let (v, p) = self.vis.band(n, i);
            let x = 5 + i as i32 * w;
            let vh = v as i32 * h / 255;
            let ph = p as i32 * h / 255;
            meter(b, x, VIS_Y + 4, w - 2, h, vh, th);
            if ph > 0 {
                b.hline(x, VIS_Y + 4 + h - ph, w - 2, th.fg);
            }
        }
    }

    /// Notes sounding now, one lane per voice, over a 7-octave keyboard.
    fn paint_piano(&self, song: &Song, b: &mut Band) {
        let th = self.theme();
        let keys = 84; // C1..B7
        let kw = (W - 8) as f32 / keys as f32;
        let ky = VIS_Y + VIS_H - 24;
        for k in 0..keys {
            let black = matches!(k % 12, 1 | 3 | 6 | 8 | 10);
            let x = 4 + (k as f32 * kw) as i32;
            let x1 = 4 + ((k + 1) as f32 * kw) as i32;
            b.fill(x, ky, (x1 - x).max(1), 20, if black { th.line } else { th.fg });
        }
        let lanes = song.info.channels as i32;
        let lh = ((ky - VIS_Y - 6) / lanes.max(1)).max(2);
        for (v, voice) in self.player.engine.voices.iter().enumerate().take(lanes as usize) {
            let y = VIS_Y + 3 + v as i32 * lh;
            b.hline(4, y + lh - 1, W - 8, th.bg);
            if let Some(p) = voice.sounding_pitch() {
                let semis = p / 64 - 12; // pitch 0 = C0
                if (0..keys).contains(&semis) {
                    let x = 4 + (semis as f32 * kw) as i32;
                    let l = voice.loudness() >> 12;
                    let c = th.meter[((l as usize) / 6).min(2)];
                    b.fill(x, y, (kw as i32).max(2), lh - 2, c);
                    b.fill(x, ky, (kw as i32).max(2), 20, th.accent);
                }
            }
        }
    }
}

/// Bottom-up meter with green/yellow/red zones.
fn meter(b: &mut Band, x: i32, y: i32, w: i32, h: i32, v: i32, th: &crate::theme::Theme) {
    let v = v.clamp(0, h);
    let z1 = h * 6 / 10;
    let z2 = h * 85 / 100;
    for (lo, hi, c) in [(0, z1, th.meter[0]), (z1, z2, th.meter[1]), (z2, h, th.meter[2])] {
        let top = v.min(hi);
        if top > lo {
            b.fill(x, y + h - top, w, top - lo, c);
        }
    }
}
