//! Wavetable drawing editor and sample overview.
use crate::app::Studio;
use crate::font::Face;
use crate::fmt::Buf;
use crate::gfx::{Band, W};
use crate::i18n::S;
use crate::input::{Key, KeyEvent};
use littletracker_engine::presets;
use littletracker_engine::song::{Song, SongView, MAX_SAMPLES, MAX_WAVES};
use littletracker_engine::LoopMode;

const LIST_W: i32 = 70;
const ED_X: i32 = LIST_W + 8;
const ED_W: i32 = W - ED_X - 6;
const ED_Y: i32 = 34;
const ED_H: i32 = 128;
const SMP_Y: i32 = 190;
const SMP_H: i32 = 72;

impl Studio {
    fn wave_values(song: &Song, w: usize, out: &mut [i8; 256]) -> usize {
        let len = song.wave_len[w] as usize;
        for i in 0..len {
            out[i] = song.waves[w][i] as i8;
        }
        len
    }

    fn store_wave(&mut self, song: &mut Song, w: usize, vals: &[i8]) {
        self.undo.wave(song, w as u8);
        if song.set_wave(w, vals).is_ok() {
            self.modified = true;
        }
    }

    fn resample(src: &[i8], dst: &mut [i8]) {
        let (n, m) = (src.len().max(1), dst.len());
        for (i, d) in dst.iter_mut().enumerate() {
            *d = src[i * n / m.max(1)];
        }
    }

    pub fn key_wave(&mut self, song: &mut Song, ev: KeyEvent) {
        if ev.key == Key::Tab {
            self.wave_side = !self.wave_side;
            return;
        }
        if self.wave_side {
            self.key_sample(song, ev);
            return;
        }
        let w = self.wave_sel as usize;
        let mut vals = [0i8; 256];
        let len = Self::wave_values(song, w, &mut vals);
        match ev.key {
            Key::PageUp => self.wave_sel = self.wave_sel.saturating_sub(1),
            Key::PageDown => self.wave_sel = (self.wave_sel + 1).min(MAX_WAVES as u8 - 1),
            Key::Left | Key::Right if len > 0 => {
                let d = if ev.shift { 8 } else { 1 };
                let x = self.wave_x as i32 + if ev.key == Key::Right { d } else { -d };
                self.wave_x = x.rem_euclid(len as i32) as u8;
            }
            Key::Up | Key::Down if len > 0 => {
                let d = if ev.shift { 16 } else { 4 } * if ev.key == Key::Up { 1 } else { -1 };
                let x = self.wave_x as usize % len;
                vals[x] = (vals[x] as i32 + d).clamp(-127, 127) as i8;
                self.store_wave(song, w, &vals[..len]);
            }
            Key::Char(c @ '1'..='6') if !ev.ctrl => {
                let mut base = [0i8; 64];
                presets::preset_wave(c as u8 - b'1', &mut base);
                let n = if len == 0 { 64 } else { len };
                let mut out = [0i8; 256];
                Self::resample(&base, &mut out[..n]);
                self.store_wave(song, w, &out[..n]);
            }
            Key::Char('+') | Key::Char('=') | Key::Char('-') if len > 0 || ev.key != Key::Char('-') => {
                let grow = ev.key != Key::Char('-');
                let n = if len == 0 { 32 } else if grow { (len * 2).min(256) } else { (len / 2).max(32) };
                let mut out = [0i8; 256];
                if len == 0 {
                    presets::preset_wave(0, &mut [0i8; 64]);
                } else {
                    Self::resample(&vals[..len], &mut out[..n]);
                }
                self.store_wave(song, w, &out[..n]);
                self.wave_x = self.wave_x.min(n as u8 - 1);
            }
            Key::Char('n') if ev.ctrl && len > 0 => {
                let peak = vals[..len].iter().map(|v| (*v as i32).abs()).max().unwrap_or(0).max(1);
                for v in &mut vals[..len] {
                    *v = (*v as i32 * 127 / peak) as i8;
                }
                self.store_wave(song, w, &vals[..len]);
            }
            Key::Delete => {
                self.undo.wave(song, w as u8);
                song.wave_len[w] = 0;
                self.modified = true;
            }
            Key::Enter => self.toggle_play(song, false),
            Key::Char(c) if !ev.ctrl => {
                if let Some(note) = self.piano_note(c) {
                    let inst = self.inst;
                    self.jam_press(song, c, note, inst);
                }
            }
            _ => {}
        }
    }

    fn key_sample(&mut self, song: &mut Song, ev: KeyEvent) {
        let k = self.sample_sel as usize;
        match ev.key {
            Key::Up => self.sample_sel = self.sample_sel.saturating_sub(1),
            Key::Down => self.sample_sel = (self.sample_sel + 1).min(MAX_SAMPLES as u8 - 1),
            Key::Left | Key::Right if song.samples[k].frames > 0 => {
                let d = if ev.key == Key::Right { 1 } else { -1 };
                let s = &mut song.samples[k];
                if ev.shift {
                    let m = (s.loop_mode as i32 + d).rem_euclid(3) as u8;
                    s.loop_mode = LoopMode::from_u8(m).unwrap_or(LoopMode::Off);
                    if s.loop_mode != LoopMode::Off && s.loop_end <= s.loop_start {
                        s.loop_start = 0;
                        s.loop_end = s.frames;
                    }
                } else {
                    s.root = (s.root as i32 - d).clamp(1, 108) as u8;
                }
                self.modified = true;
            }
            Key::Delete if song.samples[k].frames > 0 => {
                song.remove_sample(k);
                // Sample removal re-packs the bank; history cannot follow.
                self.undo.clear();
                self.modified = true;
            }
            _ => {}
        }
    }

    pub fn paint_wave(&self, song: &Song, face: &Face<'_>, b: &mut Band) {
        let th = self.theme();
        // Lists.
        b.fill(0, 18, LIST_W, 284, th.panel);
        b.vline(LIST_W, 18, 284, th.line);
        b.text6(3, 20, "WAVE", th.dim);
        for w in 0..MAX_WAVES {
            let y = 30 + w as i32 * 9;
            if !b.touches(y, 9) {
                continue;
            }
            let sel = w == self.wave_sel as usize;
            if sel {
                b.fill(0, y, LIST_W, 9, if self.wave_side { th.line } else { th.sel });
            }
            let mut s = Buf::<12>::new();
            s.str("W").hex2(w as u8).push(b' ');
            let len = song.wave_len[w];
            if len == 0 {
                s.str("--");
            } else {
                s.num(len as u32);
            }
            b.text6(3, y + 1, s.as_str(), if len == 0 { th.dim } else { th.fg });
        }
        b.text6(3, 180, "SMP", th.dim);
        for k in 0..12usize {
            let idx = (self.sample_sel as usize / 12) * 12 + k;
            if idx >= MAX_SAMPLES {
                break;
            }
            let y = 190 + k as i32 * 9;
            if !b.touches(y, 9) {
                continue;
            }
            let sel = idx == self.sample_sel as usize;
            if sel {
                b.fill(0, y, LIST_W, 9, if self.wave_side { th.sel } else { th.line });
            }
            let info = &song.samples[idx];
            let mut s = Buf::<12>::new();
            s.str("S").hex2(idx as u8).push(b' ');
            if info.frames == 0 {
                s.str("--");
            } else {
                s.num(info.frames / 1000).push(b'k');
            }
            b.text6(3, y + 1, s.as_str(), if info.frames == 0 { th.dim } else { th.fg });
        }
        // Wave editor.
        b.text16(face, ED_X, 16, self.t(S::Waves), th.dim);
        b.fill(ED_X, ED_Y, ED_W, ED_H, th.panel);
        b.frame(ED_X, ED_Y, ED_W, ED_H, th.line);
        let mid = ED_Y + ED_H / 2;
        b.hline(ED_X + 1, mid, ED_W - 2, th.line);
        let w = self.wave_sel as usize;
        let len = song.wave_len[w] as i32;
        if len > 0 && b.touches(ED_Y, ED_H) {
            let colw = ED_W - 2;
            for i in 0..len {
                let x0 = ED_X + 1 + i * colw / len;
                let x1 = ED_X + 1 + (i + 1) * colw / len;
                let v = song.waves[w][i as usize] as i8 as i32;
                let y = mid - v * (ED_H / 2 - 2) / 127;
                let (a, c) = if y < mid { (y, mid) } else { (mid, y + 1) };
                let col = if !self.wave_side && i == self.wave_x as i32 { th.cursor } else { th.accent };
                b.fill(x0, a, (x1 - x0 - 1).max(1), (c - a).max(1), col);
            }
        }
        if b.touches(ED_Y + ED_H + 2, 10) && len > 0 {
            let mut s = Buf::<24>::new();
            let v = song.waves[w][(self.wave_x as usize).min(len as usize - 1)] as i8;
            s.str("x=").num(self.wave_x as u32).str(" v=").signed(v as i32);
            b.text6(ED_X, ED_Y + ED_H + 3, s.as_str(), th.fg);
        }
        // Sample view.
        b.text16(face, ED_X, SMP_Y - 18, self.t(S::Samples), th.dim);
        b.fill(ED_X, SMP_Y, ED_W, SMP_H, th.panel);
        b.frame(ED_X, SMP_Y, ED_W, SMP_H, th.line);
        let k = self.sample_sel as u8;
        let Some((info, data)) = SongView::sample(song, k) else {
            b.text16(face, ED_X + 8, SMP_Y + 26, self.t(S::Empty), th.dim);
            return;
        };
        if b.touches(SMP_Y, SMP_H) {
            let frames = info.frames.max(1) as usize;
            let mid = SMP_Y + SMP_H / 2;
            let cols = (ED_W - 2) as usize;
            for c in 0..cols {
                let a = c * frames / cols;
                let e = ((c + 1) * frames / cols).max(a + 1).min(frames);
                let (mut lo, mut hi) = (0i32, 0i32);
                for i in (a..e).step_by(((e - a) / 16).max(1)) {
                    let v = if info.sixteen {
                        i16::from_le_bytes([data[2 * i], data[2 * i + 1]]) as i32
                    } else {
                        (data[i] as i8 as i32) << 8
                    };
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
                let s = SMP_H / 2 - 2;
                b.vline(ED_X + 1 + c as i32, mid - hi * s / 32768, ((hi - lo) * s / 32768).max(1), th.vol);
            }
            if info.loops() {
                for p in [info.loop_start, info.loop_end] {
                    let x = ED_X + 1 + (p as u64 * (ED_W - 2) as u64 / frames as u64) as i32;
                    b.vline(x, SMP_Y + 1, SMP_H - 2, th.cursor);
                }
            }
        }
        if b.touches(SMP_Y + SMP_H + 2, 30) {
            let mut s = Buf::<48>::new();
            let end = info.name.iter().position(|&c| c == 0).unwrap_or(16);
            s.bytes(&info.name[..end]);
            b.text6(ED_X, SMP_Y + SMP_H + 3, s.as_str(), th.fg);
            let mut s = Buf::<48>::new();
            s.num(info.frames).str(" fr ").num(info.rate).str("Hz ");
            s.bytes(&littletracker_engine::note_name(info.root)).push(b' ');
            s.str(match info.loop_mode {
                LoopMode::Off => "one-shot",
                LoopMode::Forward => "loop",
                LoopMode::PingPong => "ping-pong",
            });
            s.str(if info.sixteen { " 16b" } else { " 8b" });
            b.text6(ED_X, SMP_Y + SMP_H + 14, s.as_str(), th.dim);
        }
    }
}
