//! File jobs over the VFS, one bounded step per module STEP.
//!
//! * Songs on internal storage: `/data/ltracker/*.LTR` (read/write).
//! * Songs on the SD card: `/sd/ltracker/*.LTR` (read only: LittleTracker
//!   never writes to the card).
//! * File names are 8.3 (the SD volume resolves FAT short names only), so
//!   songs use `.LTR` and game banks `.LTM` on the device; `.LTRK` (the
//!   host tools' extension) is listed too where the volume allows it.
//! * Load validates the whole file first (decoder without a song), then
//!   decodes it in a second pass: a bad file never replaces the song.
//! * Save, LTM1 and WAV export write `NAME.TMP` (OPEN_CREATE|TRUNCATE),
//!   SYNC, close, then RENAME over the target, like Border Guard's save.
//!   Their bytes come from windowed encoders: no file image in RAM.
use crate::Host;
use littledors_sdk::vfs::{FileId, v11 as wire};
use littledors_sdk::{IO, INVALID};
use littletracker_engine::format::bytes::SliceSink;
use littletracker_engine::format::{ltm1, ltrk, wav};
use littletracker_engine::song::Song;
use littletracker_studio::app::{FileEntry, Job, JobResult, MAX_FILES, Settings, PatternView};
use littletracker_studio::i18n::{Lang, S};
use littletracker_studio::Studio;

pub const DATA_DIR: &str = "/data/ltracker";
pub const SD_DIR: &str = "/sd/ltracker";
const SETTINGS: &str = "/data/ltracker/SETTINGS.BIN";
const CHUNK: usize = 512;
/// WAV export length in seconds.
pub const WAV_SECONDS: u32 = 30;

/// Small path builder.
#[derive(Clone, Copy)]
pub struct Path {
    b: [u8; 64],
    n: usize,
}

impl Path {
    pub const fn new() -> Self {
        Self { b: [0; 64], n: 0 }
    }
    pub fn of(parts: &[&[u8]]) -> Self {
        let mut p = Self::new();
        for part in parts {
            for &c in *part {
                if p.n < p.b.len() {
                    p.b[p.n] = c;
                    p.n += 1;
                }
            }
        }
        p
    }
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Ltrk,
    Ltm1,
    Wav,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    // listing
    List { sd: bool, index: u32 },
    // loading
    Validate,
    Decode,
    // writing
    Mkdir,
    Open,
    Write,
    Sync,
    Rename,
}

pub struct Jobs {
    phase: Phase,
    job: Option<Job>,
    file: Option<FileId>,
    completion: Option<wire::Completion>,
    decoder: ltrk::Decoder,
    buf: [u8; CHUNK],
    // writing
    source: Source,
    target: Path,
    temp: Path,
    offset: usize,
    total: usize,
    crc: u32,
    pending: usize,
    wav_frames: u32,
    count: usize,
    pub writable: bool,
    settings_saved: Option<Settings>,
}

fn name_of(n: &[u8; 12], len: u8) -> &[u8] {
    &n[..(len as usize).min(8)]
}

pub fn encode_settings(s: &Settings) -> [u8; 12] {
    let lang = match s.lang {
        Lang::En => 0,
        Lang::Ja => 1,
        Lang::Vi => 2,
    };
    let view = match s.view {
        PatternView::Four => 0,
        PatternView::Eight => 1,
        PatternView::Two => 2,
    };
    [b'L', b'T', b'S', b'1', lang, s.dark as u8, s.high_quality as u8, s.follow as u8, view, s.octave, s.step, 0]
}

pub fn decode_settings(b: &[u8]) -> Option<Settings> {
    if b.len() < 12 || &b[..4] != b"LTS1" {
        return None;
    }
    Some(Settings {
        lang: *Lang::ALL.get(b[4] as usize)?,
        dark: b[5] != 0,
        high_quality: b[6] != 0,
        follow: b[7] != 0,
        view: [PatternView::Four, PatternView::Eight, PatternView::Two].get(b[8] as usize).copied()?,
        octave: b[9].min(8),
        step: b[10].min(16),
    })
}

impl Jobs {
    pub const fn new() -> Self {
        Self {
            phase: Phase::Idle,
            job: None,
            file: None,
            completion: None,
            decoder: ltrk::Decoder::new(),
            buf: [0; CHUNK],
            source: Source::Ltrk,
            target: Path::new(),
            temp: Path::new(),
            offset: 0,
            total: 0,
            crc: 0,
            pending: 0,
            wav_frames: 0,
            count: 0,
            writable: false,
            settings_saved: None,
        }
    }

    pub fn busy(&self) -> bool {
        self.phase != Phase::Idle
    }

    /// Exporting WAV uses the Studio's player; live audio is silent.
    pub fn exporting_audio(&self) -> bool {
        self.source == Source::Wav && matches!(self.phase, Phase::Open | Phase::Write | Phase::Sync | Phase::Rename | Phase::Mkdir)
    }

    pub fn probe(&mut self, host: &Host<'_>) {
        self.writable = host.vfs().features().is_ok_and(|f| {
            f.flags & (wire::WRITABLE_VOLUME | wire::WRITE_GRANTED) == wire::WRITABLE_VOLUME | wire::WRITE_GRANTED
        });
    }

    /// Read saved settings (synchronous, small, at start).
    pub fn load_settings(&mut self, host: &Host<'_>) -> Option<Settings> {
        let vfs = host.vfs();
        let file = vfs.open(SETTINGS).ok()?;
        let mut b = [0u8; 12];
        let n = vfs.read(file, &mut b).unwrap_or(0);
        let _ = vfs.close(file);
        let s = decode_settings(&b[..n]);
        self.settings_saved = s;
        s
    }

    /// Start saving settings when they changed since the last save.
    pub fn save_settings(&mut self, settings: &Settings) -> bool {
        if self.busy() || !self.writable || self.settings_saved == Some(*settings) {
            return false;
        }
        self.settings_saved = Some(*settings);
        self.start_write(Source::Settings, Path::of(&[SETTINGS.as_bytes()]));
        self.job = None;
        true
    }

    fn start_write(&mut self, source: Source, target: Path) {
        self.source = source;
        self.target = target;
        let t = target.as_str().as_bytes();
        let stem = t.iter().rposition(|&c| c == b'.').unwrap_or(t.len());
        self.temp = Path::of(&[&t[..stem], b".TMP"]);
        self.offset = 0;
        self.phase = Phase::Mkdir;
    }

    pub fn start(&mut self, job: Job, studio: &mut Studio, song: &Song) {
        self.job = Some(job);
        match job {
            Job::List => {
                self.count = 0;
                self.phase = Phase::List { sd: false, index: 0 };
            }
            Job::Load { .. } => {
                self.decoder = ltrk::Decoder::new();
                self.phase = Phase::Validate;
            }
            Job::Save { name, len } => {
                self.start_write(Source::Ltrk, Path::of(&[DATA_DIR.as_bytes(), b"/", name_of(&name, len), b".LTR"]))
            }
            Job::ExportLtm1 { name, len } => {
                self.start_write(Source::Ltm1, Path::of(&[DATA_DIR.as_bytes(), b"/", name_of(&name, len), b".LTM"]))
            }
            Job::ExportWav { name, len } => {
                studio.stop();
                self.start_write(Source::Wav, Path::of(&[DATA_DIR.as_bytes(), b"/", name_of(&name, len), b".WAV"]))
            }
        }
        if matches!(job, Job::Save { .. } | Job::ExportLtm1 { .. } | Job::ExportWav { .. }) && !self.writable {
            self.phase = Phase::Idle;
            self.job = None;
            studio.job_done(song, job, JobResult::Failed(S::ReadOnly));
        }
    }

    /// Run one bounded step. Returns when the job ended.
    pub fn step(&mut self, host: &Host<'_>, studio: &mut Studio, song: &mut Song) {
        if self.phase == Phase::Idle {
            return;
        }
        let result = match self.phase {
            Phase::List { .. } => self.list(host, studio),
            Phase::Validate | Phase::Decode => self.load(host, studio, song),
            _ => self.write(host, studio, song),
        };
        match result {
            Ok(false) => {}
            Ok(true) => self.finish(host, studio, song, JobResult::Done),
            Err(e) => {
                let why = match e {
                    INVALID => S::BadFile,
                    _ => S::Failed,
                };
                self.finish(host, studio, song, JobResult::Failed(why));
            }
        }
    }

    fn finish(&mut self, host: &Host<'_>, studio: &mut Studio, song: &mut Song, r: JobResult) {
        self.close(host);
        if matches!(self.job, Some(Job::ExportWav { .. })) {
            studio.stop();
        }
        self.phase = Phase::Idle;
        if let Some(job) = self.job.take() {
            if job == Job::List {
                studio.file_count = self.count as u8;
                studio.file_sel = studio.file_sel.min(studio.file_count.saturating_sub(1));
            }
            studio.job_done(song, job, r);
        }
    }

    pub fn close(&mut self, host: &Host<'_>) {
        if let Some(f) = self.file.take() {
            let _ = host.vfs().close(f);
        }
        self.completion = None;
    }

    // ------------------------------------------------------------ list

    fn list(&mut self, host: &Host<'_>, studio: &mut Studio) -> Result<bool, i32> {
        let Phase::List { sd, index } = self.phase else { return Err(IO) };
        let vfs = host.vfs();
        let dir = if sd { SD_DIR } else { DATA_DIR };
        // A few entries per step.
        let mut i = index;
        for _ in 0..4 {
            let mut out = [0u8; 80];
            let entry = vfs.read_dir(dir, i, &mut out);
            let next = |s: &mut Self| {
                if sd {
                    Ok(true)
                } else {
                    s.phase = Phase::List { sd: true, index: 0 };
                    Ok(false)
                }
            };
            let (is_dir, name) = match entry {
                Ok(Some(e)) => e,
                // A missing directory is an empty list.
                Ok(None) | Err(_) => return next(self),
            };
            i += 1;
            let upper = name.as_bytes();
            let ends = |ext: &[u8]| upper.len() > ext.len() && upper[upper.len() - ext.len()..].eq_ignore_ascii_case(ext);
            let is_song = ends(b".ltr") || ends(b".ltrk");
            if is_dir || !is_song || self.count >= MAX_FILES || upper.len() > 24 {
                continue;
            }
            let mut f = FileEntry::EMPTY;
            for (d, s) in f.name.iter_mut().zip(upper) {
                *d = s.to_ascii_uppercase();
            }
            f.len = upper.len() as u8;
            f.sd = sd;
            let path = Path::of(&[dir.as_bytes(), b"/", upper]);
            f.size = vfs.stat(path.as_str()).map(|m| m.size).unwrap_or(0);
            // Written in place; file_count changes when the listing ends.
            studio.files[self.count] = f;
            self.count += 1;
        }
        self.phase = Phase::List { sd, index: i };
        Ok(false)
    }

    // ------------------------------------------------------------ load

    fn load(&mut self, host: &Host<'_>, studio: &mut Studio, song: &mut Song) -> Result<bool, i32> {
        let Some(Job::Load { index }) = self.job else { return Err(IO) };
        let vfs = host.vfs();
        let file = match self.file {
            Some(f) => f,
            None => {
                let e = studio.files[index as usize];
                let path = Path::of(&[if e.sd { SD_DIR } else { DATA_DIR }.as_bytes(), b"/", &e.name[..e.len as usize]]);
                let f = vfs.open(path.as_str())?;
                self.file = Some(f);
                f
            }
        };
        // 2 KiB per step.
        for _ in 0..4 {
            let n = vfs.read(file, &mut self.buf)?;
            if n == 0 {
                self.decoder.finish().map_err(|_| INVALID)?;
                let _ = vfs.close(file);
                self.file = None;
                if self.phase == Phase::Validate {
                    // Valid: now replace the song.
                    studio.stop();
                    studio.jam_all_off();
                    self.decoder = ltrk::Decoder::new();
                    self.phase = Phase::Decode;
                    return Ok(false);
                }
                return Ok(true);
            }
            let r = if self.phase == Phase::Validate {
                self.decoder.feed(None, &self.buf[..n])
            } else {
                self.decoder.feed(Some(song), &self.buf[..n])
            };
            if r.is_err() {
                if self.phase == Phase::Decode {
                    // The file changed between the passes: never leave a
                    // half-loaded song behind.
                    studio.new_song(song);
                }
                return Err(INVALID);
            }
        }
        Ok(false)
    }

    // ------------------------------------------------------------ write

    /// Fill `buf` with the next piece of the file; returns its length.
    fn produce(&mut self, studio: &mut Studio, song: &Song) -> Result<usize, i32> {
        match self.source {
            Source::Settings => {
                let b = encode_settings(&studio.settings);
                if self.offset >= b.len() {
                    return Ok(0);
                }
                self.buf[..b.len()].copy_from_slice(&b);
                Ok(b.len())
            }
            Source::Ltrk => {
                if self.offset == 0 {
                    let (total, crc) = ltrk::measure(song);
                    self.total = total;
                    self.crc = crc;
                }
                if self.offset >= self.total {
                    return Ok(0);
                }
                Ok(ltrk::write_window(song, self.crc, &mut self.buf, self.offset))
            }
            Source::Ltm1 => {
                let mut b = ltm1::Builder::new();
                b.add_song(song).map_err(|_| INVALID)?;
                let (total, crc) = b.measure().map_err(|_| INVALID)?;
                self.total = total;
                self.crc = crc;
                if self.offset >= total {
                    return Ok(0);
                }
                Ok(b.write_window(total, crc, &mut self.buf, self.offset))
            }
            Source::Wav => {
                let rate = studio.player.rate();
                if self.offset == 0 {
                    self.wav_frames = rate * WAV_SECONDS;
                    let mut sink = SliceSink::new(&mut self.buf);
                    wav::write_header(&mut sink, rate, 2, self.wav_frames);
                    let n = sink.len;
                    studio.play_song(song, 0, 0);
                    return Ok(n);
                }
                if self.wav_frames == 0 {
                    return Ok(0);
                }
                let frames = (self.wav_frames as usize).min(CHUNK / 4);
                let mut pcm = [0i16; CHUNK / 2];
                studio.player.render(song, &mut pcm[..frames * 2]);
                for (d, s) in self.buf.chunks_exact_mut(2).zip(&pcm[..frames * 2]) {
                    d.copy_from_slice(&s.to_le_bytes());
                }
                self.wav_frames -= frames as u32;
                Ok(frames * 4)
            }
        }
    }

    fn write(&mut self, host: &Host<'_>, studio: &mut Studio, song: &Song) -> Result<bool, i32> {
        let vfs = host.vfs();
        let mut out = [0u8; 8];
        // Finish a pending operation first.
        let count = if let Some(t) = self.completion {
            let Some(c) = vfs.poll(t, &mut out)? else { return Ok(false) };
            self.completion = None;
            Some(c)
        } else {
            None
        };
        if let Some(count) = count {
            self.advance(host, count, &out)?;
            return Ok(self.phase == Phase::Idle);
        }
        let issued = match self.phase {
            Phase::Mkdir => {
                if self.source == Source::Settings || self.target.as_str().starts_with(DATA_DIR) {
                    match vfs.mkdir(DATA_DIR) {
                        Ok(s) => s,
                        // Exists already (or cannot be made: Open reports it).
                        Err(_) => wire::Started::Done(0),
                    }
                } else {
                    wire::Started::Done(0)
                }
            }
            Phase::Open => vfs.open_ex(self.temp.as_str(), wire::OPEN_WRITE | wire::OPEN_CREATE | wire::OPEN_TRUNCATE)?,
            Phase::Write => {
                let n = self.produce(studio, song)?;
                if n == 0 {
                    self.phase = Phase::Sync;
                    return Ok(false);
                }
                self.pending = n;
                vfs.write(self.file.ok_or(IO)?, &self.buf[..n])?
            }
            Phase::Sync => vfs.sync(self.file.ok_or(IO)?)?,
            Phase::Rename => vfs.rename(self.temp.as_str(), self.target.as_str())?,
            _ => return Err(IO),
        };
        match issued {
            wire::Started::Pending(t) => self.completion = Some(t),
            wire::Started::Done(c) => self.advance(host, c, &out)?,
        }
        Ok(self.phase == Phase::Idle)
    }

    fn advance(&mut self, host: &Host<'_>, count: usize, out: &[u8; 8]) -> Result<(), i32> {
        self.phase = match self.phase {
            Phase::Mkdir => Phase::Open,
            Phase::Open if count == 8 => {
                self.file = Some(littledors_sdk::vfs::Client::opened(out)?);
                Phase::Write
            }
            Phase::Write if count == self.pending => {
                self.offset += count;
                Phase::Write
            }
            Phase::Sync if count == 0 => {
                // CLOSE is synchronous (VFS 1.0), as in Border Guard's save.
                host.vfs().close(self.file.take().ok_or(IO)?)?;
                Phase::Rename
            }
            Phase::Rename if count == 0 => Phase::Idle,
            _ => return Err(IO),
        };
        Ok(())
    }
}
