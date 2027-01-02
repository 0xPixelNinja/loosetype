//! Cuts a long recording where it is quietest, so that no word is split. The model also drops
//! words from long recordings, and memory grows with their length.

use loosetype_contracts::limits::SAMPLE_RATE;

const SECOND: usize = SAMPLE_RATE as usize;
pub const LONGEST: usize = 24 * SECOND;
/// Cuts are looked for this far back from the longest piece.
const SEARCH: usize = 12 * SECOND;
/// A last piece shorter than this has too little context to be heard well.
const SHORTEST_LAST: usize = 5 * SECOND;
/// Long enough to prefer a pause between words to the short closure inside one.
const QUIET: usize = SECOND / 5;
const STEP: usize = SECOND / 50;

pub fn split(mut samples: &[f32]) -> Vec<&[f32]> {
    let mut pieces = Vec::new();
    while samples.len() > LONGEST {
        let end = LONGEST.min(samples.len() - SHORTEST_LAST);
        let (piece, rest) = samples.split_at(quietest(samples, LONGEST - SEARCH, end));
        pieces.push(piece);
        samples = rest;
    }
    pieces.push(samples);
    pieces
}

/// The middle of the quietest stretch between `start` and `end`.
fn quietest(samples: &[f32], start: usize, end: usize) -> usize {
    let energy =
        |from: &usize| -> f32 { samples[*from..*from + QUIET].iter().map(|s| s * s).sum() };
    (start..=end - QUIET)
        .step_by(STEP)
        .min_by(|a, b| energy(a).total_cmp(&energy(b)))
        .map_or(end, |from| from + QUIET / 2)
}

#[cfg(test)]
mod tests {
    use loosetype_testkit::samples::{silence, speech_like};

    use super::*;

    #[test]
    fn keeps_a_short_recording_whole() {
        let samples = speech_like(24_000);
        assert_eq!(split(&samples), [&samples[..]]);
    }

    #[test]
    fn cuts_inside_a_pause_and_loses_nothing() {
        let samples = [speech_like(18_000), silence(600), speech_like(15_000)].concat();
        let pieces = split(&samples);
        assert_eq!(pieces.len(), 2);
        assert!((18 * SECOND..=18 * SECOND + 3 * SECOND / 5).contains(&pieces[0].len()));
        assert_eq!(pieces.concat(), samples);
    }

    #[test]
    fn bounds_every_piece_even_without_a_pause() {
        for ms in [24_001, 28_000, 600_000] {
            let samples = speech_like(ms);
            let pieces = split(&samples);
            assert!(pieces.iter().all(|p| p.len() <= LONGEST), "{ms} ms");
            assert!(pieces.iter().all(|p| p.len() >= SHORTEST_LAST), "{ms} ms");
            assert_eq!(pieces.concat(), samples, "{ms} ms");
        }
    }
}
