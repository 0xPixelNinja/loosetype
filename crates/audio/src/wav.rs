//! 16 kHz mono 16-bit WAV, as this crate writes it.

use loosetype_contracts::limits::SAMPLE_RATE;
use loosetype_contracts::{ErrorCode, Result};

const HEADER: usize = 44;

pub fn encode(pcm: &[i16]) -> Vec<u8> {
    let data_len = pcm.len() as u32 * 2;
    let mut bytes = Vec::with_capacity(HEADER + data_len as usize);
    bytes.extend(b"RIFF");
    bytes.extend((36 + data_len).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    // PCM, one channel.
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(SAMPLE_RATE.to_le_bytes());
    bytes.extend((SAMPLE_RATE * 2).to_le_bytes());
    bytes.extend(2_u16.to_le_bytes());
    bytes.extend(16_u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(data_len.to_le_bytes());
    bytes.extend(pcm.iter().flat_map(|s| s.to_le_bytes()));
    bytes
}

pub fn decode(bytes: &[u8]) -> Result<Vec<i16>> {
    let data = bytes
        .get(HEADER..)
        .filter(|data| bytes.starts_with(b"RIFF") && data.len() % 2 == 0)
        .ok_or(ErrorCode::InvalidInput)?;
    let (samples, _) = data.as_chunks::<2>();
    Ok(samples.iter().map(|b| i16::from_le_bytes(*b)).collect())
}
