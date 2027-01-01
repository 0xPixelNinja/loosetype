//! 16 kHz mono 16-bit FLAC. `flacenc` only encodes, so reading back is done here
//! (RFC 9639).

mod decode;

use flacenc::component::BitRepr;
use flacenc::error::Verify;
use loosetype_contracts::limits::SAMPLE_RATE;
use loosetype_contracts::{Error, ErrorCode, Result};

pub use decode::decode;

pub fn encode(pcm: &[i16]) -> Result<Vec<u8>> {
    let failed = || Error::new(ErrorCode::Internal);
    let config = flacenc::config::Encoder::default()
        .into_verified()
        .map_err(|_| failed())?;
    let samples: Vec<i32> = pcm.iter().copied().map(i32::from).collect();
    let source = flacenc::source::MemSource::from_samples(&samples, 1, 16, SAMPLE_RATE as usize);
    let stream = flacenc::encode_with_fixed_block_size(&config, source, config.block_size)
        .map_err(|_| failed())?;
    let mut sink = flacenc::bitsink::ByteSink::new();
    stream.write(&mut sink).map_err(|_| failed())?;
    Ok(sink.as_slice().to_vec())
}
