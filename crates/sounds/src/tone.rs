//! The two cues, made from sine notes so that there are no sound files.

use std::f32::consts::{PI, TAU};
use std::time::Duration;

use loosetype_contracts::Cue;

/// Quiet enough to stay in the background, and to leak little into the microphone.
const PEAK: f32 = 0.12;
/// Each note fades in and out over this long, which is what keeps it from clicking.
const FADE: Duration = Duration::from_millis(8);

/// One channel at `rate` samples per second.
pub fn samples(cue: Cue, rate: u32) -> Vec<f32> {
    let (notes, length) = match cue {
        // C5 up to G5.
        Cue::Started => ([523.25, 783.99], Duration::from_millis(45)),
        // E5 down to A4.
        Cue::Stopped => ([659.25, 440.0], Duration::from_millis(60)),
    };
    let rate = rate as f32;
    let count = (length.as_secs_f32() * rate) as usize;
    let fade = FADE.as_secs_f32() * rate;
    notes
        .into_iter()
        .flat_map(|pitch| {
            (0..count).map(move |i| {
                let edge = i.min(count - 1 - i) as f32;
                let envelope = 0.5 - 0.5 * (PI * (edge / fade).min(1.0)).cos();
                PEAK * envelope * (TAU * pitch * i as f32 / rate).sin()
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATES: [u32; 3] = [16_000, 44_100, 48_000];
    const CUES: [Cue; 2] = [Cue::Started, Cue::Stopped];

    fn crossings(samples: &[f32]) -> usize {
        samples
            .windows(2)
            .filter(|pair| (pair[0] < 0.0) != (pair[1] < 0.0))
            .count()
    }

    #[test]
    fn cues_are_short_and_quiet() {
        for rate in RATES {
            for cue in CUES {
                let samples = samples(cue, rate);
                assert!(samples.len() < (rate as usize * 150) / 1000, "{cue:?}");
                assert!(samples.iter().all(|s| s.abs() <= PEAK), "{cue:?}");
            }
        }
    }

    #[test]
    fn cues_do_not_click() {
        // The highest pitch at full level cannot move further than this in one sample.
        for rate in RATES {
            let step = PEAK * TAU * 800.0 / rate as f32;
            for cue in CUES {
                let samples = samples(cue, rate);
                assert!(samples[0].abs() < 1e-6, "{cue:?}");
                assert!(samples[samples.len() - 1].abs() < 1e-6, "{cue:?}");
                assert!(samples.windows(2).all(|p| (p[1] - p[0]).abs() <= step));
            }
        }
    }

    #[test]
    fn starting_rises_and_stopping_falls() {
        let half = |cue| {
            let all = samples(cue, 48_000);
            let (first, second) = all.split_at(all.len() / 2);
            (crossings(first), crossings(second))
        };
        let (first, second) = half(Cue::Started);
        assert!(second > first);
        let (first, second) = half(Cue::Stopped);
        assert!(second < first);
    }
}
