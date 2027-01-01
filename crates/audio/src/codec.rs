use loosetype_contracts::limits::SAMPLE_RATE;
use loosetype_contracts::{AudioCodec, Codec, EncodedAudio, Private, Result};

use crate::{flac, wav};

/// Stores audio as 16-bit FLAC, or as WAV if the FLAC encoder fails.
pub struct FlacCodec;

impl AudioCodec for FlacCodec {
    fn encode(&self, samples: &[f32]) -> Result<EncodedAudio> {
        let pcm: Vec<i16> = samples.iter().copied().map(to_pcm).collect();
        let (codec, bytes) = match flac::encode(&pcm) {
            Ok(bytes) => (Codec::Flac, bytes),
            Err(error) => {
                tracing::warn!(code = %error.code, "FLAC encoding failed, storing WAV");
                (Codec::Wav, wav::encode(&pcm))
            }
        };
        Ok(EncodedAudio {
            codec,
            duration_ms: (pcm.len() as u64 * 1000 / u64::from(SAMPLE_RATE)) as u32,
            bytes: Private::new(bytes),
        })
    }

    fn decode(&self, audio: &EncodedAudio) -> Result<Private<Vec<f32>>> {
        let pcm = match audio.codec {
            Codec::Flac => flac::decode(audio.bytes.expose())?,
            Codec::Wav => wav::decode(audio.bytes.expose())?,
        };
        Ok(Private::new(pcm.into_iter().map(from_pcm).collect()))
    }
}

fn to_pcm(sample: f32) -> i16 {
    // The cast saturates, so full scale becomes `i16::MAX`.
    (sample * 32_768.0).round() as i16
}

fn from_pcm(sample: i16) -> f32 {
    f32::from(sample) / 32_768.0
}

#[cfg(test)]
mod tests {
    use loosetype_contracts::ErrorCode;
    use loosetype_testkit::samples::speech_between_silence;

    use super::*;

    fn round_trip(pcm: &[i16]) {
        let samples: Vec<f32> = pcm.iter().copied().map(from_pcm).collect();
        let encoded = FlacCodec.encode(&samples).unwrap();
        assert_eq!(FlacCodec.decode(&encoded).unwrap().into_inner(), samples);
    }

    /// Noise, which the encoder cannot predict.
    fn noise(len: usize) -> Vec<i16> {
        let mut state = 0x2545_f491_u32;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as i16
            })
            .collect()
    }

    #[test]
    fn every_16_bit_value_survives() {
        round_trip(&(i16::MIN..=i16::MAX).collect::<Vec<_>>());
    }

    #[test]
    fn any_length_and_content_survives() {
        for len in [0, 1, 2, 15, 16, 33, 4095, 4096, 4097, 12_289] {
            round_trip(&noise(len));
            round_trip(&vec![0; len]);
            round_trip(&vec![-1234; len]);
        }
        let square: Vec<i16> = (0..9000)
            .map(|i| if i % 50 < 25 { i16::MAX } else { i16::MIN })
            .collect();
        round_trip(&square);
    }

    #[test]
    fn speech_is_stored_as_smaller_flac() {
        let samples = speech_between_silence(500, 2000, 500);
        let encoded = FlacCodec.encode(&samples).unwrap();
        assert_eq!(encoded.codec, Codec::Flac);
        assert_eq!(encoded.duration_ms, 3000);
        assert!(encoded.bytes.expose().len() < samples.len() * 2);
        let decoded = FlacCodec.decode(&encoded).unwrap().into_inner();
        assert_eq!(decoded.len(), samples.len());
        for (was, is) in samples.iter().zip(&decoded) {
            assert!((was - is).abs() <= 1.0 / 32_768.0);
        }
    }

    #[test]
    fn wav_is_read_back() {
        let pcm = noise(1000);
        let audio = EncodedAudio {
            codec: Codec::Wav,
            duration_ms: 62,
            bytes: Private::new(wav::encode(&pcm)),
        };
        let decoded = FlacCodec.decode(&audio).unwrap().into_inner();
        assert_eq!(decoded, pcm.into_iter().map(from_pcm).collect::<Vec<_>>());
    }

    #[test]
    fn damaged_audio_is_an_error_not_a_crash() {
        let samples: Vec<f32> = noise(5000).into_iter().map(from_pcm).collect();
        let good = FlacCodec.encode(&samples).unwrap();
        let bytes = good.bytes.expose();
        let decode = |bytes: Vec<u8>| {
            FlacCodec.decode(&EncodedAudio {
                bytes: Private::new(bytes),
                ..good.clone()
            })
        };
        for end in (0..bytes.len()).step_by(7) {
            assert_eq!(
                decode(bytes[..end].to_vec()).unwrap_err().code,
                ErrorCode::InvalidInput
            );
        }
        for at in (0..bytes.len()).step_by(11) {
            let mut damaged = bytes.clone();
            damaged[at] ^= 0x5a;
            // Some header bytes do not matter; what matters is that nothing panics.
            let _ = decode(damaged);
        }
        let mut damaged = bytes.clone();
        damaged[bytes.len() / 2] ^= 1;
        assert!(decode(damaged).is_err());
    }
}
