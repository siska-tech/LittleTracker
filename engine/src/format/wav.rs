//! RIFF WAVE header for 16-bit PCM (used by the host renderer and the
//! studio's WAV export).
use super::bytes::Sink;

pub const HEADER: usize = 44;

/// Write a 44-byte header for `frames` frames of 16-bit PCM.
pub fn write_header(sink: &mut dyn Sink, rate: u32, channels: u16, frames: u32) {
    let block = channels as u32 * 2;
    let data = frames * block;
    sink.put(b"RIFF");
    sink.u32(36 + data);
    sink.put(b"WAVEfmt ");
    sink.u32(16);
    sink.u16(1);
    sink.u16(channels);
    sink.u32(rate);
    sink.u32(rate * block);
    sink.u16(block as u16);
    sink.u16(16);
    sink.put(b"data");
    sink.u32(data);
}
