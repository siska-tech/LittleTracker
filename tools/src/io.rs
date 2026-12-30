//! File helpers: LTRK / LTM1 / MOD loading, writing, WAV files.
use littletracker_engine::format::bytes::Sink;
use littletracker_engine::format::{ltrk, modfile, wav, FormatError};
use littletracker_engine::Song;
use std::path::Path;

pub struct VecSink(pub Vec<u8>);

impl Sink for VecSink {
    fn put(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }
}

pub fn new_song() -> Box<Song> {
    // ~124 KiB: fine on the main thread stack once, then moved to the heap.
    Box::new(Song::new())
}

pub fn ltrk_bytes(song: &Song) -> Vec<u8> {
    let mut s = VecSink(Vec::new());
    ltrk::write(song, &mut s);
    s.0
}

/// Decode LTRK bytes, feeding them in uneven pieces like a device would.
pub fn decode_ltrk(data: &[u8], song: &mut Song) -> Result<(), FormatError> {
    let mut d = Box::new(ltrk::Decoder::new());
    for chunk in data.chunks(509) {
        d.feed(Some(song), chunk)?;
    }
    d.finish()
}

pub fn validate_ltrk(data: &[u8]) -> Result<(), FormatError> {
    let mut d = Box::new(ltrk::Decoder::new());
    for chunk in data.chunks(512) {
        d.feed(None, chunk)?;
    }
    d.finish()
}

pub enum Kind {
    Ltrk,
    Ltm1,
    Mod,
    Wav,
    Unknown,
}

pub fn sniff(data: &[u8]) -> Kind {
    if data.starts_with(b"LTRK") {
        Kind::Ltrk
    } else if data.starts_with(b"LTM1") {
        Kind::Ltm1
    } else if data.starts_with(b"RIFF") {
        Kind::Wav
    } else if data.len() >= 1084 && matches!(&data[1080..1084], b"M.K." | b"M!K!" | b"4CHN" | b"FLT4") {
        Kind::Mod
    } else {
        Kind::Unknown
    }
}

/// Load an editable song from LTRK or MOD.
pub fn load_song(path: &Path) -> Result<Box<Song>, String> {
    let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut song = new_song();
    match sniff(&data) {
        Kind::Ltrk => decode_ltrk(&data, &mut song).map_err(|e| format!("{}: {e:?}", path.display()))?,
        Kind::Mod => {
            let rep = modfile::import(&data, &mut song).map_err(|e| format!("{}: {e:?}", path.display()))?;
            eprintln!("MOD import: {rep:?}");
        }
        _ => return Err(format!("{}: not an LTRK or MOD file", path.display())),
    }
    Ok(song)
}

pub fn write_wav(path: &Path, rate: u32, frames: &[i16]) -> std::io::Result<()> {
    let mut s = VecSink(Vec::with_capacity(44 + frames.len() * 2));
    wav::write_header(&mut s, rate, 2, (frames.len() / 2) as u32);
    for v in frames {
        s.0.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(path, s.0)
}

/// Read a 16-bit PCM WAV: (rate, channels, samples).
pub fn read_wav(data: &[u8]) -> Result<(u32, u16, Vec<i16>), String> {
    if data.len() < 12 || &data[..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return Err("not a RIFF/WAVE file".into());
    }
    let mut pos = 12;
    let (mut rate, mut channels, mut bits) = (0u32, 0u16, 0u16);
    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let len = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body = data.get(pos + 8..(pos + 8 + len).min(data.len())).ok_or("truncated chunk")?;
        if id == b"fmt " && body.len() >= 16 {
            channels = u16::from_le_bytes([body[2], body[3]]);
            rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
            bits = u16::from_le_bytes([body[14], body[15]]);
        } else if id == b"data" {
            if bits != 16 || channels == 0 {
                return Err(format!("unsupported WAV: {bits} bit, {channels} channels"));
            }
            let s = body.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
            return Ok((rate, channels, s));
        }
        pos += 8 + len + (len & 1);
    }
    Err("no data chunk".into())
}
