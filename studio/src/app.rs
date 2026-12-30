//! Studio state, global keys, playback control and the frame (top and
//! bottom bars). Each screen lives in `screens/` as more `impl Studio`.
use crate::font::Face;
use crate::gfx::{Band, W};
use crate::i18n::{Lang, S};
use crate::input::{piano, Key, KeyEvent};
use crate::theme::{Theme, DARK, LIGHT};
use crate::undo::{Clip, Undo};
use crate::vis::Vis;
use littletracker_engine::song::{Cell, Song, MAX_CHANNELS, NO_PATTERN};
use littletracker_engine::{Player, Quality};

/// Song voices (8) + preview voices (4).
pub type StudioPlayer = Player<12>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Pattern,
    Song,
    Instrument,
    Wave,
    Mixer,
    File,
    Settings,
    Help,
}

impl Screen {
    pub const ALL: [Screen; 8] =
        [Screen::Pattern, Screen::Song, Screen::Instrument, Screen::Wave, Screen::Mixer, Screen::File, Screen::Settings, Screen::Help];
    pub fn title(self) -> S {
        match self {
            Screen::Pattern => S::ScrPattern,
            Screen::Song => S::ScrSong,
            Screen::Instrument => S::ScrInstrument,
            Screen::Wave => S::ScrWave,
            Screen::Mixer => S::ScrMixer,
            Screen::File => S::ScrFile,
            Screen::Settings => S::ScrSettings,
            Screen::Help => S::ScrHelp,
        }
    }
    fn hint(self) -> S {
        match self {
            Screen::Pattern => S::HintPattern,
            Screen::Song => S::HintSong,
            Screen::Instrument => S::HintInst,
            Screen::Wave => S::WaveHint,
            Screen::Mixer => S::HintMixer,
            Screen::File => S::HintFile,
            Screen::Settings => S::HintSettings,
            Screen::Help => S::HintHelp,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternView {
    Four,
    Eight,
    Two,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub lang: Lang,
    pub dark: bool,
    pub high_quality: bool,
    pub follow: bool,
    pub view: PatternView,
    pub octave: u8,
    pub step: u8,
}

impl Settings {
    pub const DEFAULT: Self =
        Self { lang: Lang::En, dark: true, high_quality: true, follow: true, view: PatternView::Four, octave: 4, step: 1 };
}

/// Cursor field inside a pattern cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Field {
    Note,
    InstHi,
    InstLo,
    VolHi,
    VolLo,
    Fx1Cmd,
    Fx1Hi,
    Fx1Lo,
    Fx2Cmd,
    Fx2Hi,
    Fx2Lo,
}

impl Field {
    pub const ALL: [Field; 11] = [
        Field::Note,
        Field::InstHi,
        Field::InstLo,
        Field::VolHi,
        Field::VolLo,
        Field::Fx1Cmd,
        Field::Fx1Hi,
        Field::Fx1Lo,
        Field::Fx2Cmd,
        Field::Fx2Hi,
        Field::Fx2Lo,
    ];
    pub fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub order: u8,
    pub row: u8,
    pub ch: u8,
    pub field: Field,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    pub ch0: u8,
    pub ch1: u8,
    pub row0: u8,
    pub row1: u8,
}

/// A transient message in the bottom bar.
#[derive(Clone, Copy)]
pub struct Message {
    pub text: S,
    pub until: u32,
    pub warn: bool,
}

/// Work the platform performs over several STEPs (VFS, export).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    /// Read the directory listings into `files`.
    List,
    Load { index: u8 },
    Save { name: [u8; 12], len: u8 },
    ExportLtm1 { name: [u8; 12], len: u8 },
    ExportWav { name: [u8; 12], len: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobResult {
    Done,
    Failed(S),
}

pub const MAX_FILES: usize = 24;

/// One entry of the file browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileEntry {
    pub name: [u8; 24],
    pub len: u8,
    pub size: u32,
    /// On the read-only SD card.
    pub sd: bool,
    pub kind: u8,
}

impl FileEntry {
    pub const EMPTY: Self = Self { name: [0; 24], len: 0, size: 0, sd: false, kind: 0 };
    pub fn name(&self) -> &str {
        core::str::from_utf8(&self.name[..self.len as usize]).unwrap_or("?")
    }
}

pub struct Studio {
    pub player: StudioPlayer,
    pub settings: Settings,
    pub screen: Screen,
    pub cur: Cursor,
    pub block: Option<Block>,
    pub anchor: Option<(u8, u8)>,
    pub edit: bool,
    pub inst: u8,
    pub undo: Undo,
    pub clip: Clip,
    pub message: Option<Message>,
    pub modified: bool,
    pub now: u32,
    pub quit: bool,
    quit_armed: u32,
    pub loop_pattern: bool,
    /// Held piano key -> preview slot.
    jam: [(char, u8); 4],
    pub vis: Vis,
    // Song screen
    pub song_row: u8,
    pub song_ch: u8,
    pub song_field: u8,
    pub song_side: bool,
    // Instrument screen
    pub inst_field: u8,
    pub macro_kind: u8,
    pub macro_pos: u8,
    pub macro_edit: bool,
    pub preset: u8,
    // Wave screen
    pub wave_sel: u8,
    pub wave_x: u8,
    pub sample_sel: u8,
    pub wave_side: bool,
    // Mixer
    pub mix_ch: u8,
    pub solo: Option<u8>,
    pub muted: [bool; MAX_CHANNELS],
    pub vis_mode: u8,
    // File screen
    pub files: [FileEntry; MAX_FILES],
    pub file_count: u8,
    pub file_sel: u8,
    pub listed: bool,
    pub naming: bool,
    pub name: [u8; 12],
    pub name_len: u8,
    pub name_action: u8,
    pub current_name: [u8; 12],
    pub current_len: u8,
    pub discard_armed: u32,
    // Settings / help
    pub set_sel: u8,
    /// Set when settings change; the platform persists them and clears it.
    pub settings_changed: bool,
    pub help_top: u8,
    /// Text being typed into the song title/author.
    pub text_edit: Option<u8>,
    pub job: Option<Job>,
    pub busy: bool,
}

impl Studio {
    pub const fn new(rate: u32) -> Self {
        Self {
            player: Player::new(rate),
            settings: Settings::DEFAULT,
            screen: Screen::Pattern,
            cur: Cursor { order: 0, row: 0, ch: 0, field: Field::Note },
            block: None,
            anchor: None,
            edit: false,
            inst: 0,
            undo: Undo::new(),
            clip: Clip::new(),
            message: None,
            modified: false,
            now: 0,
            quit: false,
            quit_armed: 0,
            loop_pattern: false,
            jam: [('\0', 0); 4],
            vis: Vis::new(),
            song_row: 0,
            song_ch: 0,
            song_field: 0,
            song_side: false,
            inst_field: 0,
            macro_kind: 0,
            macro_pos: 0,
            macro_edit: false,
            preset: 0,
            wave_sel: 0,
            wave_x: 0,
            sample_sel: 0,
            wave_side: false,
            mix_ch: 0,
            solo: None,
            muted: [false; MAX_CHANNELS],
            vis_mode: 0,
            files: [FileEntry::EMPTY; MAX_FILES],
            file_count: 0,
            file_sel: 0,
            listed: false,
            naming: false,
            name: [0; 12],
            name_len: 0,
            name_action: 0,
            current_name: *b"SONG\0\0\0\0\0\0\0\0",
            current_len: 4,
            discard_armed: 0,
            set_sel: 0,
            settings_changed: false,
            help_top: 0,
            text_edit: None,
            job: None,
            busy: false,
        }
    }

    pub fn theme(&self) -> &'static Theme {
        if self.settings.dark { &DARK } else { &LIGHT }
    }

    pub fn lang(&self) -> Lang {
        self.settings.lang
    }

    pub fn t(&self, s: S) -> &'static str {
        s.get(self.settings.lang)
    }

    pub fn say(&mut self, text: S) {
        self.message = Some(Message { text, until: self.now.wrapping_add(2500), warn: false });
    }

    pub fn warn(&mut self, text: S) {
        self.message = Some(Message { text, until: self.now.wrapping_add(4000), warn: true });
    }

    /// Called once per platform step with a millisecond clock.
    pub fn tick(&mut self, song: &Song, now_ms: u32) {
        self.now = now_ms;
        if let Some(m) = self.message {
            if (now_ms.wrapping_sub(m.until) as i32) >= 0 {
                self.message = None;
            }
        }
        self.player.engine.quality = if self.settings.high_quality { Quality::HIGH } else { Quality::LOW };
        self.player.engine.capture = matches!(self.screen, Screen::Mixer);
        if self.player.playing && self.settings.follow {
            let p = self.player.position();
            self.cur.order = p.order;
            self.cur.row = p.row;
        }
        self.apply_mutes();
        if self.player.engine.capture {
            self.vis.update(&mut self.player, now_ms);
        }
        let _ = song;
    }

    fn apply_mutes(&mut self) {
        for c in 0..MAX_CHANNELS {
            let m = match self.solo {
                Some(s) => s as usize != c,
                None => self.muted[c],
            };
            self.player.seq.channels[c].muted = m;
        }
    }

    /// Audio: render interleaved stereo frames (the platform's pump).
    pub fn render(&mut self, song: &Song, out: &mut [i16]) {
        self.player.render(song, out);
    }

    // ------------------------------------------------------------ playback

    pub fn play_song(&mut self, song: &Song, order: u8, row: u8) {
        self.player.seq.loop_pattern = self.loop_pattern;
        self.player.play(song, order.min(song.info.order_len.saturating_sub(1)), row);
        self.apply_mutes();
    }

    pub fn stop(&mut self) {
        self.player.stop();
    }

    pub fn toggle_play(&mut self, song: &Song, from_cursor: bool) {
        if self.player.playing {
            self.stop();
        } else if from_cursor {
            self.play_song(song, self.cur.order, self.cur.row);
        } else {
            self.play_song(song, self.cur.order, 0);
        }
    }

    // ------------------------------------------------------------ helpers

    /// Pattern id under the cursor (allocating nothing).
    pub fn cur_pattern(&self, song: &Song) -> u8 {
        song.orders[self.cur.order as usize][self.cur.ch as usize]
    }

    pub fn cell_at(song: &Song, pat: u8, row: u8) -> Cell {
        if pat == NO_PATTERN {
            return Cell::EMPTY;
        }
        song.pattern_cells(pat).and_then(|c| c.get(row as usize).copied()).unwrap_or(Cell::EMPTY)
    }

    /// The pattern for the cursor's order/channel, creating one when the
    /// slot is empty. Records the order change for undo.
    pub fn ensure_pattern(&mut self, song: &mut Song) -> Option<u8> {
        let (o, c) = (self.cur.order as usize, self.cur.ch as usize);
        let id = song.orders[o][c];
        if id != NO_PATTERN {
            return Some(id);
        }
        match song.unused_pattern_id() {
            Some(id) => {
                self.undo.order(song, o as u8, c as u8);
                song.orders[o][c] = id;
                Some(id)
            }
            None => {
                self.warn(S::PoolFull);
                None
            }
        }
    }

    /// Write one cell with undo.
    pub fn write_cell(&mut self, song: &mut Song, pat: u8, row: u8, cell: Cell) -> bool {
        self.undo.cell(song, pat, row);
        match song.set_cell(pat, row as usize, cell) {
            Ok(()) => {
                self.modified = true;
                true
            }
            Err(_) => {
                self.warn(S::PoolFull);
                false
            }
        }
    }

    pub fn instrument_count(song: &Song) -> u8 {
        song.instrument_count().max(1) as u8
    }

    // ------------------------------------------------------------ keys

    pub fn key(&mut self, song: &mut Song, ev: KeyEvent) {
        if !ev.down {
            if let Key::Char(c) = ev.key {
                self.jam_release(c);
            }
            return;
        }
        if self.busy {
            return;
        }
        if self.naming || self.text_edit.is_some() {
            self.key_text(song, ev);
            return;
        }
        if self.global_key(song, ev) {
            return;
        }
        match self.screen {
            Screen::Pattern => self.key_pattern(song, ev),
            Screen::Song => self.key_song(song, ev),
            Screen::Instrument => self.key_instrument(song, ev),
            Screen::Wave => self.key_wave(song, ev),
            Screen::Mixer => self.key_mixer(song, ev),
            Screen::File => self.key_file(song, ev),
            Screen::Settings => self.key_settings(song, ev),
            Screen::Help => self.key_help(ev),
        }
    }

    fn goto(&mut self, s: Screen) {
        if s == Screen::File && self.screen != Screen::File {
            self.listed = false;
            self.job = Some(Job::List);
        }
        self.screen = s;
        self.jam_all_off();
    }

    fn global_key(&mut self, song: &mut Song, ev: KeyEvent) -> bool {
        match ev.key {
            Key::F(n @ 1..=8) => {
                self.goto(Screen::ALL[n as usize - 1]);
                true
            }
            Key::F(9) => {
                self.toggle_play(song, ev.shift);
                true
            }
            Key::F(10) => {
                self.loop_pattern = !self.loop_pattern;
                self.player.seq.loop_pattern = self.loop_pattern;
                true
            }
            Key::Char(c @ '1'..='8') if ev.ctrl => {
                self.goto(Screen::ALL[(c as u8 - b'1') as usize]);
                true
            }
            Key::Char('z') if ev.ctrl => {
                if self.undo.undo(song) {
                    self.modified = true;
                    self.say(S::Undone);
                } else {
                    self.say(S::NothingUndo);
                }
                true
            }
            Key::Char('y') if ev.ctrl => {
                if self.undo.redo(song) {
                    self.modified = true;
                    self.say(S::Redone);
                }
                true
            }
            Key::Char('s') if ev.ctrl => {
                let (name, len) = (self.current_name, self.current_len);
                self.job = Some(Job::Save { name, len });
                self.busy = true;
                true
            }
            Key::Char('r') if ev.ctrl => {
                self.toggle_play(song, false);
                true
            }
            Key::Char('l') if ev.ctrl => {
                self.loop_pattern = !self.loop_pattern;
                self.player.seq.loop_pattern = self.loop_pattern;
                true
            }
            Key::Esc => {
                if self.screen != Screen::Pattern {
                    self.goto(Screen::Pattern);
                    return true;
                }
                if self.block.is_some() {
                    self.block = None;
                    self.anchor = None;
                    return true;
                }
                if self.player.playing {
                    self.stop();
                    return true;
                }
                if self.quit_armed != 0 && self.now.wrapping_sub(self.quit_armed) < 3000 {
                    self.quit = true;
                } else {
                    self.quit_armed = self.now.max(1);
                    self.warn(if self.modified { S::KeepSong } else { S::QuitAgain });
                }
                true
            }
            Key::Char('[') => {
                self.settings.octave = self.settings.octave.saturating_sub(1);
                true
            }
            Key::Char(']') => {
                self.settings.octave = (self.settings.octave + 1).min(8);
                true
            }
            Key::Char('{') => {
                self.settings.step = self.settings.step.saturating_sub(1);
                true
            }
            Key::Char('}') => {
                self.settings.step = (self.settings.step + 1).min(16);
                true
            }
            Key::Char('<') => {
                self.inst = self.inst.saturating_sub(1);
                true
            }
            Key::Char('>') => {
                self.inst = (self.inst + 1).min(littletracker_engine::song::MAX_INSTRUMENTS as u8 - 1);
                true
            }
            _ => false,
        }
    }

    // ------------------------------------------------------------ jam

    /// Note value for a piano key at the current octave.
    pub fn piano_note(&self, c: char) -> Option<u8> {
        let semi = piano(c)?;
        let n = self.settings.octave as u16 * 12 + semi as u16 + 1;
        (n <= 108).then_some(n as u8)
    }

    /// Preview a note on a free preview voice (keyboard jam).
    pub fn jam_press(&mut self, song: &Song, c: char, note: u8, inst: u8) {
        let c = c.to_ascii_lowercase();
        if self.jam.iter().any(|&(k, _)| k == c) {
            return;
        }
        let slot = (0..4u8).find(|s| !self.jam.iter().any(|&(k, sl)| k != '\0' && sl == *s)).unwrap_or(0);
        if let Some(j) = self.jam.iter_mut().find(|(k, _)| *k == '\0') {
            *j = (c, slot);
        }
        self.player.preview_on(song, slot as usize, inst, note);
    }

    pub fn jam_release(&mut self, c: char) {
        let c = c.to_ascii_lowercase();
        for j in &mut self.jam {
            if j.0 == c {
                self.player.preview_off(j.1 as usize);
                *j = ('\0', 0);
            }
        }
    }

    pub fn jam_all_off(&mut self) {
        self.player.preview_all_off();
        self.jam = [('\0', 0); 4];
    }

    // ------------------------------------------------------------ text entry

    fn key_text(&mut self, song: &mut Song, ev: KeyEvent) {
        if let Some(which) = self.text_edit {
            if which == 2 {
                // Instrument names take part in undo as a snapshot.
                self.undo.instrument(song, self.inst);
            }
            let inst = self.inst as usize;
            let target: &mut [u8] = match which {
                0 => &mut song.title,
                1 => &mut song.author,
                _ => &mut song.instruments[inst].name,
            };
            let len = target.iter().position(|&b| b == 0).unwrap_or(target.len());
            match ev.key {
                Key::Enter | Key::Esc => self.text_edit = None,
                Key::Backspace if len > 0 => {
                    target[len - 1] = 0;
                    self.modified = true;
                }
                Key::Char(c) if (' '..='~').contains(&c) && len < target.len() => {
                    target[len] = if ev.shift { c.to_ascii_uppercase() } else { c } as u8;
                    self.modified = true;
                }
                _ => {}
            }
            return;
        }
        match ev.key {
            Key::Esc => self.naming = false,
            Key::Enter if self.name_len > 0 => {
                self.naming = false;
                let (name, len) = (self.name, self.name_len);
                self.job = Some(match self.name_action {
                    0 => Job::Save { name, len },
                    1 => Job::ExportLtm1 { name, len },
                    _ => Job::ExportWav { name, len },
                });
                if self.name_action == 0 {
                    self.current_name = name;
                    self.current_len = len;
                }
                self.busy = true;
            }
            Key::Backspace if self.name_len > 0 => self.name_len -= 1,
            Key::Char(c) if (c.is_ascii_alphanumeric() || c == '_' || c == '-') && self.name_len < 8 => {
                self.name[self.name_len as usize] = c.to_ascii_uppercase() as u8;
                self.name_len += 1;
            }
            _ => {}
        }
    }

    /// The platform reports the end of a job.
    pub fn job_done(&mut self, song: &Song, job: Job, result: JobResult) {
        self.busy = false;
        match (job, result) {
            (Job::List, _) => self.listed = true,
            (Job::Save { .. }, JobResult::Done) => {
                self.modified = false;
                self.say(S::Saved);
                self.job = Some(Job::List);
            }
            (Job::Load { index }, JobResult::Done) => {
                self.modified = false;
                self.undo.clear();
                self.cur = Cursor { order: 0, row: 0, ch: 0, field: Field::Note };
                self.block = None;
                let f = self.files[index as usize];
                let stem = f.name().split('.').next().unwrap_or("SONG").as_bytes();
                let n = stem.len().min(8);
                self.current_name = [0; 12];
                self.current_name[..n].copy_from_slice(&stem[..n]);
                self.current_len = n as u8;
                self.say(S::Loaded);
                self.goto(Screen::Pattern);
            }
            (Job::ExportLtm1 { .. } | Job::ExportWav { .. }, JobResult::Done) => {
                self.say(S::Exported);
                self.job = Some(Job::List);
            }
            (_, JobResult::Failed(s)) => self.warn(s),
        }
        let _ = song;
    }

    /// A new, empty song with one instrument.
    pub fn new_song(&mut self, song: &mut Song) {
        self.stop();
        song.init_default();
        Song::set_text(&mut song.title, "Untitled");
        littletracker_engine::presets::install_waves(song);
        song.instruments[0] = littletracker_engine::presets::preset(15);
        song.instruments[1] = littletracker_engine::presets::preset(1);
        song.instruments[2] = littletracker_engine::presets::preset(7);
        song.instruments[3] = littletracker_engine::presets::preset(8);
        song.instruments[4] = littletracker_engine::presets::preset(9);
        self.undo.clear();
        self.modified = false;
        self.cur = Cursor { order: 0, row: 0, ch: 0, field: Field::Note };
        self.current_name = *b"SONG\0\0\0\0\0\0\0\0";
        self.current_len = 4;
    }

    // ------------------------------------------------------------ paint

    pub fn paint(&self, song: &Song, face: &Face<'_>, b: &mut Band) {
        let th = self.theme();
        b.clear(th.bg);
        match self.screen {
            Screen::Pattern => self.paint_pattern(song, face, b),
            Screen::Song => self.paint_song(song, face, b),
            Screen::Instrument => self.paint_instrument(song, face, b),
            Screen::Wave => self.paint_wave(song, face, b),
            Screen::Mixer => self.paint_mixer(song, face, b),
            Screen::File => self.paint_file(song, face, b),
            Screen::Settings => self.paint_settings(song, face, b),
            Screen::Help => self.paint_help(face, b),
        }
        self.paint_top(song, face, b);
        self.paint_bottom(face, b);
    }

    fn paint_top(&self, song: &Song, face: &Face<'_>, b: &mut Band) {
        if !b.touches(0, 16) {
            return;
        }
        let th = self.theme();
        b.fill(0, 0, W, 16, th.bar);
        // Screen tabs as numbered dots, then the title.
        for (i, s) in Screen::ALL.iter().enumerate() {
            let x = 3 + i as i32 * 7;
            let c = if *s == self.screen { th.bar_fg } else { crate::gfx::mix(th.bar, th.bar_fg, 90) };
            b.fill(x, 6, 5, 5, c);
        }
        b.text16(face, 62, 0, self.t(self.screen.title()), th.bar_fg);
        // Right side: transport, position, tempo.
        let mut s = crate::fmt::Buf::<40>::new();
        let pos = self.player.position();
        let (state, color) = if self.player.playing { (S::Playing, th.ok) } else { (S::Stopped, th.bar_fg) };
        if self.player.playing {
            s.hex2(pos.order).push(b':').hex2(pos.row);
        } else {
            s.hex2(self.cur.order).push(b':').hex2(self.cur.row);
        }
        s.push(b' ').num(self.player.seq.bpm.max(song.info.bpm) as u32);
        let x = W - 4 - 6 * s.len() as i32;
        b.text6(x, 4, s.as_str(), th.bar_fg);
        let label = self.t(state);
        let lw = face.width(label);
        b.text16(face, x - lw - 6, 0, label, color);
        if self.loop_pattern {
            b.text6(x - lw - 20, 4, "L", th.cursor);
        }
        if self.edit {
            b.fill(0, 15, W, 1, th.edit);
        }
    }

    fn paint_bottom(&self, face: &Face<'_>, b: &mut Band) {
        if !b.touches(304, 16) {
            return;
        }
        let th = self.theme();
        b.fill(0, 304, W, 16, th.panel);
        b.hline(0, 304, W, th.line);
        if self.busy {
            b.text16(face, 4, 304, self.t(S::Working), th.cursor);
            return;
        }
        match self.message {
            Some(m) => {
                b.text16(face, 4, 304, self.t(m.text), if m.warn { th.warn } else { th.ok });
            }
            None => {
                b.text16(face, 4, 304, self.t(self.screen.hint()), th.dim);
            }
        }
    }
}
