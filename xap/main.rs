//! LittleTracker XAP for LittleDOʳS (PicoCalc RP2350 GENERAL).
//!
//! Cooperative STEP loop, in this order: audio pump (keeps ~96 ms queued),
//! input, file jobs, then at most 16 display row transfers. The screen is
//! painted by `littletracker-studio` in 16-row bands; unchanged rows are
//! skipped by hash and only the changed span is presented.
#![cfg_attr(not(test), no_std)]
#![cfg_attr(not(test), no_main)]

mod jobs;
mod keys;

use littledors_sdk::{Api, CONTINUE, DEINIT, INIT, INVALID, IO, STEP, STOP, UNSUPPORTED, audio, display, input, io, vfs};
use littletracker_engine::song::Song;
use littletracker_studio::{Band, Face, Studio, H, W};

const EMPTY_RECT: display::Rect = display::Rect { x: 0, y: 0, width: 0, height: 0 };
/// Rows per paint band (8 x 640 B = 5 KiB of RAM).
const BAND: usize = 8;
/// Frames kept queued (16 kHz: 96 ms).
const QUEUE_TARGET: u32 = 1536;
const BLOCK: u32 = 128;
/// Render-time histogram: 25 us buckets up to 10 ms.
const BUCKET_US: u64 = 25;
const BUCKETS: usize = 400;

pub struct Host<'a> {
    api: &'a Api,
    owner: u32,
}

impl Host<'_> {
    fn call(&self, op: u32, request: &[u8], response: &mut [u8]) -> i32 {
        // SDK checks the supplied buffers against the foreground image.
        unsafe {
            (self.api.dispatch)(self.owner, op, request.as_ptr(), request.len() as u32, response.as_mut_ptr(), response.len() as u32)
        }
    }
    fn now(&self) -> Result<u64, i32> {
        let mut reply = [0; 8];
        status(self.call(io::MONOTONIC, &io::VERSION, &mut reply))?;
        Ok(u64::from_le_bytes(reply))
    }
    fn input(&self) -> input::Client<'_> {
        unsafe { input::Client::new(self.api, self.owner) }
    }
    pub fn vfs(&self) -> vfs::Client<'_> {
        unsafe { vfs::Client::new(self.api, self.owner) }
    }
    fn display(&self, request: &[u8]) -> Result<[u8; display::RESPONSE], i32> {
        let mut reply = [0; display::RESPONSE];
        status(self.call(display::DISPATCH, request, &mut reply))?;
        if reply[..3] != request[..3] {
            return Err(IO);
        }
        Ok(reply)
    }
    fn audio(&self, request: &[u8]) -> Result<[u8; audio::RESPONSE], i32> {
        let mut reply = [0; audio::RESPONSE];
        status(self.call(audio::DISPATCH, request, &mut reply))?;
        if reply[..3] != request[..3] {
            return Err(IO);
        }
        Ok(reply)
    }
    fn log(&self, message: &[u8]) {
        self.call(littledors_sdk::LOG, message, &mut []);
    }
}

fn status(code: i32) -> Result<(), i32> {
    if code == 0 { Ok(()) } else { Err(code) }
}
fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn hash_row(row: &[u16]) -> u64 {
    let mut h0: u32 = 0x811c_9dc5;
    let mut h1: u32 = 0x9e37_79b9;
    for pair in row.chunks_exact(4) {
        let v0 = pair[0] as u32 | (pair[1] as u32) << 16;
        let v1 = pair[2] as u32 | (pair[3] as u32) << 16;
        h0 = h0.rotate_left(5).wrapping_add(v0) ^ h1;
        h1 = h1.rotate_left(7).wrapping_add(v1) ^ h0;
    }
    (u64::from(h1) << 32) | u64::from(h0)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Draw {
    Idle,
    Line,
    Transfer(u32),
    Present,
    Fence(u32),
}

struct Metrics {
    blocks: u32,
    max_us: u64,
    total_us: u64,
    hist: [u32; BUCKETS],
    over: u32,
    frames: u32,
    rows_sent: u32,
    rows_skipped: u32,
    paint_us_max: u64,
    started: u64,
}

impl Metrics {
    const fn new() -> Self {
        Self { blocks: 0, max_us: 0, total_us: 0, hist: [0; BUCKETS], over: 0, frames: 0, rows_sent: 0, rows_skipped: 0, paint_us_max: 0, started: 0 }
    }
    fn block(&mut self, us: u64) {
        self.blocks = self.blocks.wrapping_add(1);
        self.total_us += us;
        self.max_us = self.max_us.max(us);
        match self.hist.get_mut((us / BUCKET_US) as usize) {
            Some(b) => *b += 1,
            None => self.over += 1,
        }
    }
    fn percentile(&self, p: u32) -> u64 {
        let need = (self.blocks as u64 * p as u64).div_ceil(100);
        let mut seen = 0u64;
        for (i, &c) in self.hist.iter().enumerate() {
            seen += c as u64;
            if seen >= need && need > 0 {
                return (i as u64 + 1) * BUCKET_US;
            }
        }
        self.max_us
    }
}

struct App {
    opening: bool,
    quitting: bool,
    face_map: Option<vfs::immutable::Mapping>,
    face: Face<'static>,
    focus: Option<input::Focus>,
    repeat: keys::Repeat,
    display: u32,
    audio: u32,
    audio_started: bool,
    rate: u32,
    pcm: [u8; audio::HEADER + audio::MAX_WRITE],
    pcm_start: usize,
    pcm_end: usize,
    band: [u16; W as usize * BAND],
    packet: [u8; display::WORKER_BYTES],
    row_hash: [u64; H as usize],
    rows_valid: bool,
    phase: Draw,
    y: u16,
    dirty: (u16, u16),
    next_draw: u64,
    last_draw: u64,
    force_draw: bool,
    was_animated: bool,
    jobs: jobs::Jobs,
    metrics: Metrics,
    last_ms: u32,
}

impl App {
    const fn new() -> Self {
        Self {
            opening: true,
            quitting: false,
            face_map: None,
            face: Face::NONE,
            focus: None,
            repeat: keys::Repeat::new(),
            display: 0,
            audio: 0,
            audio_started: false,
            rate: 16_000,
            pcm: [0; audio::HEADER + audio::MAX_WRITE],
            pcm_start: 0,
            pcm_end: 0,
            band: [0; W as usize * BAND],
            packet: [0; display::WORKER_BYTES],
            row_hash: [0; H as usize],
            rows_valid: false,
            phase: Draw::Idle,
            y: 0,
            dirty: (u16::MAX, 0),
            next_draw: 0,
            last_draw: 0,
            force_draw: true,
            was_animated: false,
            jobs: jobs::Jobs::new(),
            metrics: Metrics::new(),
            last_ms: 0,
        }
    }

    fn start(&mut self, host: &Host<'_>, studio: &mut Studio, song: &mut Song) -> Result<(), i32> {
        self.metrics.started = host.now()?;
        let caps = host.display(&display::header(display::QUERY, 0, 0, 0, EMPTY_RECT, 0))?;
        if caps[3] != display::Format::Rgb565 as u8
            || word(&caps, 8) != 0x0140_0140
            || u16::from_le_bytes([caps[16], caps[17]]) < 640
            || caps[18] & 1 == 0
        {
            return Err(UNSUPPORTED);
        }
        self.load_face(host);
        self.focus = Some(host.input().acquire()?);
        let lease = host.display(&display::header(display::ACQUIRE, 0, 0, 0, EMPTY_RECT, 0))?;
        self.display = word(&lease, 8);
        match self.acquire_audio(host) {
            Ok(()) => {}
            Err(UNSUPPORTED) => host.log(b"LTRACK: audio unavailable\r\n"),
            Err(e) => return Err(e),
        }
        // Studio::new() is const at 16 kHz; follow the device rate.
        if studio.player.rate() != self.rate {
            studio.player.set_rate(self.rate);
        }
        studio.new_song(song);
        self.jobs.probe(host);
        if let Some(s) = self.jobs.load_settings(host) {
            studio.settings = s;
        }
        self.opening = false;
        Ok(())
    }

    fn load_face(&mut self, host: &Host<'_>) {
        let vfs = host.vfs();
        if vfs.discover_immutable().is_err() {
            host.log(b"LTRACK: no immutable assets; ASCII font only\r\n");
            return;
        }
        let Ok(map) = vfs.map_immutable("/assets/face.ldf") else {
            host.log(b"LTRACK: /assets/face.ldf missing; ASCII font only\r\n");
            return;
        };
        // The mapping stays leased until retire, which drops the face first.
        let bytes = unsafe {
            core::slice::from_raw_parts(core::ptr::with_exposed_provenance(map.address as usize), map.length as usize)
        };
        match Face::open(bytes) {
            Some(face) => {
                self.face = face;
                self.face_map = Some(map);
            }
            None => {
                let _ = vfs.unmap_immutable(map);
                host.log(b"LTRACK: face.ldf is not LDF1\r\n");
            }
        }
    }

    fn acquire_audio(&mut self, host: &Host<'_>) -> Result<(), i32> {
        let reply = host.audio(&audio::header(audio::QUERY, 0, 0, 0))?;
        let caps = audio::Caps::decode(&reply)?;
        let rate = caps.check(0, 2, audio::SOURCE_PCM)?;
        let reply = host.audio(&audio::header(audio::ACQUIRE, 0, rate, 2))?;
        self.audio = word(&reply, 4);
        self.rate = rate;
        Ok(())
    }

    // ---------------------------------------------------------------- audio

    fn pump(&mut self, host: &Host<'_>, studio: &mut Studio, song: &Song) -> Result<(), i32> {
        if self.audio == 0 {
            return Ok(());
        }
        for _ in 0..16 {
            let answer = host.audio(&audio::header(audio::STATUS, self.audio, 0, 0))?;
            let st = audio::Status::decode(&answer);
            if st.state == audio::STATE_FAULTED {
                return Err(IO);
            }
            if self.pcm_start == self.pcm_end {
                // Whole 128-frame blocks only (steady control rate and
                // comparable timing), unless the queue is close to empty.
                let room = st.free.min(QUEUE_TARGET.saturating_sub(st.queued)).min(BLOCK);
                if room == 0 || (room < BLOCK && st.queued > 2 * BLOCK) {
                    return Ok(());
                }
                let frames = room as usize;
                let mut pcm = [0i16; BLOCK as usize * 2];
                if self.jobs.exporting_audio() {
                    // The player renders the WAV export meanwhile.
                } else {
                    let t0 = host.now()?;
                    studio.render(song, &mut pcm[..frames * 2]);
                    if frames == BLOCK as usize {
                        self.metrics.block(host.now()?.saturating_sub(t0));
                    }
                }
                self.pcm_start = audio::HEADER;
                self.pcm_end = audio::HEADER + frames * 4;
                for (d, s) in self.pcm[audio::HEADER..self.pcm_end].chunks_exact_mut(2).zip(&pcm) {
                    d.copy_from_slice(&s.to_le_bytes());
                }
            }
            let begin = self.pcm_start - audio::HEADER;
            self.pcm[begin..self.pcm_start].copy_from_slice(&audio::header(audio::WRITE, self.audio, 0, 0));
            let answer = host.audio(&self.pcm[begin..self.pcm_end])?;
            let accepted = word(&answer, 4) as usize * 4;
            if accepted > self.pcm_end - self.pcm_start {
                return Err(IO);
            }
            self.pcm_start += accepted;
            if !self.audio_started && accepted != 0 {
                host.audio(&audio::header(audio::START, self.audio, 0, 0))?;
                self.audio_started = true;
            }
            if accepted == 0 {
                return Ok(());
            }
        }
        Ok(())
    }

    // ---------------------------------------------------------------- input

    fn read_input(&mut self, host: &Host<'_>, studio: &mut Studio, song: &mut Song, now: u64) -> Result<(), i32> {
        let client = host.input();
        let focus = self.focus.as_ref().ok_or(IO)?;
        for _ in 0..16 {
            let Some(event) = client.poll(focus)? else { break };
            if matches!(event.kind, input::RESET | input::DISCONNECT) {
                self.repeat.clear();
                studio.jam_all_off();
                continue;
            }
            if event.kind != input::KEY {
                continue;
            }
            let raw = keys::Raw {
                code: event.code,
                modifiers: event.modifiers,
                down: event.flags & input::DOWN != 0,
                usage: event.flags & input::USAGE != 0,
                repeat: event.flags & input::REPEAT != 0,
            };
            if let Some(ev) = keys::translate(raw) {
                self.repeat.event(ev, now);
                studio.key(song, ev);
                self.force_draw = true;
            }
        }
        if let Some(ev) = self.repeat.tick(now) {
            studio.key(song, ev);
            self.force_draw = true;
        }
        Ok(())
    }

    // ---------------------------------------------------------------- display

    fn draw(&mut self, host: &Host<'_>, studio: &Studio, song: &Song, now: u64) -> Result<(), i32> {
        for _ in 0..16 {
            if let Draw::Transfer(ticket) = self.phase {
                if !self.poll_display(host, display::Kind::Transfer, ticket)? {
                    return Ok(());
                }
                self.y += 1;
                self.phase = if self.y < H as u16 { Draw::Line } else { Draw::Present };
            }
            match self.phase {
                Draw::Idle => {
                    // 30 fps while something moves and right away after a
                    // key. A still screen only changes on input or a job
                    // result (both force a frame), so 1 fps is a safety net:
                    // each frame repaints all 40 bands (ARM model: ~5 M
                    // instructions), even when no row ends up being sent.
                    let animated = studio.player.playing || studio.message.is_some() || studio.busy;
                    let period = if animated { 33_333 } else { 1_000_000 };
                    // The frame that removes a message or the play cursor.
                    self.force_draw |= self.was_animated && !animated;
                    self.was_animated = animated;
                    // Forced frames: at most one per 33 ms (key repeat).
                    let forced = self.force_draw && now >= self.last_draw + 33_333;
                    if now < self.next_draw && !forced {
                        return Ok(());
                    }
                    self.force_draw = false;
                    self.last_draw = now;
                    self.next_draw = now + period;
                    self.y = 0;
                    self.dirty = (u16::MAX, 0);
                    self.phase = Draw::Line;
                }
                Draw::Line => {
                    let y = self.y as usize;
                    if y % BAND == 0 {
                        let t0 = host.now()?;
                        let mut band = Band::new(y as i32, &mut self.band);
                        studio.paint(song, &self.face, &mut band);
                        self.metrics.paint_us_max = self.metrics.paint_us_max.max(host.now()?.saturating_sub(t0));
                    }
                    let off = (y % BAND) * W as usize;
                    let row = &self.band[off..off + W as usize];
                    let h = hash_row(row);
                    if self.rows_valid && self.row_hash[y] == h {
                        self.metrics.rows_skipped += 1;
                        self.y += 1;
                        if self.y >= H as u16 {
                            self.phase = Draw::Present;
                        }
                        continue;
                    }
                    self.row_hash[y] = h;
                    self.dirty = (self.dirty.0.min(self.y), self.dirty.1.max(self.y));
                    let rect = display::Rect { x: 0, y: self.y, width: W as u16, height: 1 };
                    let stride = W as usize * 2;
                    self.packet[..display::HEADER].copy_from_slice(&display::header(
                        display::TRANSFER,
                        display::Format::Rgb565 as u8,
                        self.display,
                        0,
                        rect,
                        stride as u32,
                    ));
                    for (d, s) in self.packet[display::HEADER..display::HEADER + stride].chunks_exact_mut(2).zip(row) {
                        d.copy_from_slice(&s.to_le_bytes());
                    }
                    let ticket = word(&host.display(&self.packet[..display::HEADER + stride])?, 4);
                    self.metrics.rows_sent += 1;
                    self.phase = Draw::Transfer(ticket);
                }
                Draw::Transfer(_) => return Err(IO),
                Draw::Present => {
                    if self.dirty.0 == u16::MAX {
                        self.phase = Draw::Idle;
                        return Ok(());
                    }
                    let bounds = display::Rect { x: 0, y: self.dirty.0, width: W as u16, height: self.dirty.1 - self.dirty.0 + 1 };
                    let ticket = word(&host.display(&display::header(display::PRESENT, 0, self.display, 0, bounds, 0))?, 4);
                    self.phase = Draw::Fence(ticket);
                    return Ok(());
                }
                Draw::Fence(ticket) => {
                    if self.poll_display(host, display::Kind::Present, ticket)? {
                        self.rows_valid = true;
                        self.metrics.frames = self.metrics.frames.wrapping_add(1);
                        self.phase = Draw::Idle;
                    }
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    fn poll_display(&self, host: &Host<'_>, kind: display::Kind, ticket: u32) -> Result<bool, i32> {
        let reply = host.display(&display::header(display::POLL, kind as u8, self.display, ticket, EMPTY_RECT, 0))?;
        match reply[3] {
            0 => Ok(false),
            x if x == display::Outcome::Complete as u8 => Ok(true),
            _ => Err(IO),
        }
    }

    // ---------------------------------------------------------------- step

    fn step(&mut self, host: &Host<'_>, studio: &mut Studio, song: &mut Song) -> Result<i32, i32> {
        if self.opening {
            self.start(host, studio, song)?;
            return Ok(CONTINUE);
        }
        if self.quitting {
            // Release the devices first, then persist the settings.
            if self.display != 0 || self.audio != 0 {
                self.release_io(host);
                return Ok(CONTINUE);
            }
            if self.jobs.busy() {
                self.jobs.step(host, studio, song);
                return Ok(CONTINUE);
            }
            if studio.settings_changed {
                studio.settings_changed = false;
                if self.jobs.save_settings(&studio.settings) {
                    return Ok(CONTINUE);
                }
            }
            return Ok(0);
        }
        let now = host.now()?;
        self.pump(host, studio, song)?;
        self.read_input(host, studio, song, now)?;
        let ms = (now / 1000) as u32;
        if ms != self.last_ms {
            self.last_ms = ms;
            studio.tick(song, ms);
        }
        if !self.jobs.busy() {
            if let Some(job) = studio.job.take() {
                self.jobs.start(job, studio, song);
            }
        }
        if self.jobs.busy() {
            self.jobs.step(host, studio, song);
            self.force_draw |= !self.jobs.busy();
        }
        if studio.quit && !self.jobs.busy() {
            self.quitting = true;
            return Ok(CONTINUE);
        }
        self.pump(host, studio, song)?;
        self.draw(host, studio, song, now)?;
        Ok(CONTINUE)
    }

    fn release_io(&mut self, host: &Host<'_>) {
        if self.audio != 0 {
            let underruns = host
                .audio(&audio::header(audio::STATUS, self.audio, 0, 0))
                .map(|r| audio::Status::decode(&r).underruns)
                .unwrap_or(0);
            self.report(host, underruns);
            let _ = host.audio(&audio::header(audio::RELEASE, self.audio, 0, 0));
            self.audio = 0;
        }
        if self.display != 0 {
            let _ = host.display(&display::header(display::STOP, 0, self.display, 0, EMPTY_RECT, 0));
            self.display = 0;
        }
        if let Some(focus) = self.focus.take() {
            let _ = host.input().release(focus);
        }
    }

    fn retire(&mut self, host: &Host<'_>) {
        self.release_io(host);
        self.jobs.close(host);
        self.face = Face::NONE;
        if let Some(map) = self.face_map.take() {
            let _ = host.vfs().unmap_immutable(map);
        }
    }

    /// One log line with audio timing (this is how hardware numbers are
    /// collected; see PERFORMANCE-REPORT.md).
    fn report(&self, host: &Host<'_>, underruns: u32) {
        let m = &self.metrics;
        let avg = if m.blocks == 0 { 0 } else { m.total_us / m.blocks as u64 };
        let mut out = littletracker_studio::fmt::Buf::<240>::new();
        let fields: [(&str, u64); 12] = [
            ("rate", self.rate as u64),
            ("blocks", m.blocks as u64),
            ("block_us_avg", avg),
            ("p95", m.percentile(95)),
            ("p99", m.percentile(99)),
            ("max", m.max_us),
            ("over10ms", m.over as u64),
            ("underruns", underruns as u64),
            ("frames", m.frames as u64),
            ("rows_sent", m.rows_sent as u64),
            ("rows_skipped", m.rows_skipped as u64),
            ("paint_band_max_us", m.paint_us_max),
        ];
        out.str("LTRACK");
        for (k, v) in fields {
            out.push(b' ').str(k).push(b'=').num(v.min(u32::MAX as u64) as u32);
        }
        out.str("\r\n");
        host.log(out.as_bytes());
    }
}

static mut APP: App = App::new();
static mut STUDIO: Studio = Studio::new(16_000);
/// All-zero bytes are a valid Song (see the invariant on `Song`): .bss, not
/// 125 KiB of image. `Studio::new_song` clears it in place at start.
static mut SONG: core::mem::MaybeUninit<Song> = core::mem::MaybeUninit::zeroed();

/// # Safety
/// The OS launches one instance and serializes entry calls and teardown.
#[unsafe(no_mangle)]
#[unsafe(link_section = ".text.module_entry")]
pub unsafe extern "C" fn module_entry(api: *const Api, owner: u32, op: u32, _argument: u32) -> i32 {
    let Some(api) = (unsafe { api.as_ref() }).filter(|api| api.compatible(0)) else {
        return INVALID;
    };
    let host = Host { api, owner };
    let app = unsafe { &mut *core::ptr::addr_of_mut!(APP) };
    let studio = unsafe { &mut *core::ptr::addr_of_mut!(STUDIO) };
    let song = unsafe { (*core::ptr::addr_of_mut!(SONG)).assume_init_mut() };
    match op {
        INIT => 0,
        STEP => app.step(&host, studio, song).unwrap_or_else(|error| {
            host.log(b"LTRACK: foreground I/O failed\r\n");
            error
        }),
        STOP | DEINIT => {
            app.retire(&host);
            0
        }
        _ => INVALID,
    }
}

#[cfg(not(test))]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // An undefined instruction enters the OS native fault path.
    unsafe { core::arch::asm!("udf #0", options(noreturn)) }
}
