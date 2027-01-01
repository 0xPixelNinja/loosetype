//! Whether anyone spoke. It only answers; the audio is never touched.

use earshot::{Detector, FRAME_SIZE};

/// About 130 ms of voice, so that a click or a cough does not count.
const VOICED_FRAMES: u32 = 8;

#[derive(Default)]
pub struct SpeechCheck {
    detector: Box<Detector>,
    pending: Vec<f32>,
    voiced: u32,
}

impl SpeechCheck {
    pub fn push(&mut self, samples: &[f32]) {
        if self.heard() {
            return;
        }
        self.pending.extend_from_slice(samples);
        let (frames, _) = self.pending.as_chunks::<FRAME_SIZE>();
        for frame in frames {
            if self.detector.predict(frame.as_slice()).is_voice() {
                self.voiced += 1;
            }
        }
        let used = frames.len() * FRAME_SIZE;
        self.pending.drain(..used);
    }

    pub fn heard(&self) -> bool {
        self.voiced >= VOICED_FRAMES
    }
}

#[cfg(test)]
mod tests {
    use loosetype_testkit::samples::{silence, speech_between_silence};

    use super::*;

    #[test]
    fn hears_speech_in_pieces_but_not_silence_or_a_click() {
        let mut quiet = SpeechCheck::default();
        let mut click = silence(2000);
        click[8000..8080].fill(0.9);
        quiet.push(&click);
        assert!(!quiet.heard());

        let mut spoken = SpeechCheck::default();
        for piece in speech_between_silence(500, 1500, 500).chunks(100) {
            spoken.push(piece);
        }
        assert!(spoken.heard());
    }
}
