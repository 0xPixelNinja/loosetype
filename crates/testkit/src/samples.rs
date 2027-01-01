//! Made by arithmetic, so the repository holds no recording of anyone.

use loosetype_contracts::limits::SAMPLE_RATE;

fn samples_in(ms: u32) -> usize {
    (ms as usize * SAMPLE_RATE as usize) / 1000
}

pub fn silence(ms: u32) -> Vec<f32> {
    vec![0.0; samples_in(ms)]
}

/// A voice-like buzz with four syllables a second. Loud enough for a level meter and a speech
/// check, and the same on every run.
pub fn speech_like(ms: u32) -> Vec<f32> {
    use std::f32::consts::TAU;
    (0..samples_in(ms))
        .map(|i| {
            let t = i as f32 / SAMPLE_RATE as f32;
            let syllable = (TAU * 2.0 * t).sin().abs();
            let voice: f32 = (1..=12)
                .map(|h| {
                    let hz = 120.0 * h as f32;
                    let formant = 1.0 / (1.0 + ((hz - 600.0) / 250.0).powi(2))
                        + 0.5 / (1.0 + ((hz - 1200.0) / 300.0).powi(2));
                    formant * (TAU * hz * t).sin()
                })
                .sum();
            0.1 * syllable * voice
        })
        .collect()
}

/// For tests of cut first and last words.
pub fn speech_between_silence(before_ms: u32, speech_ms: u32, after_ms: u32) -> Vec<f32> {
    [
        silence(before_ms),
        speech_like(speech_ms),
        silence(after_ms),
    ]
    .concat()
}
