use std::sync::{Arc, Mutex};

use loosetype_contracts::*;

#[derive(Clone, Default)]
pub struct FakeOverlay {
    shown: Arc<Mutex<Option<BarPlacement>>>,
    announced: Arc<Mutex<Vec<String>>>,
    dropped: Arc<Mutex<Option<BarSpot>>>,
}

impl FakeOverlay {
    pub fn shown(&self) -> Option<BarPlacement> {
        *self.shown.lock().unwrap()
    }

    /// Where the next drag ends. Without one the bar is put back.
    pub fn drop_at(&self, spot: BarSpot) {
        *self.dropped.lock().unwrap() = Some(spot);
    }

    pub fn announced(&self) -> Vec<String> {
        self.announced.lock().unwrap().clone()
    }
}

impl OverlayHost for FakeOverlay {
    fn show(&self, placement: BarPlacement) -> Result<()> {
        *self.shown.lock().unwrap() = Some(placement);
        Ok(())
    }

    fn hide(&self) -> Result<()> {
        *self.shown.lock().unwrap() = None;
        Ok(())
    }

    fn drag(&self) -> Result<Option<BarSpot>> {
        Ok(self.dropped.lock().unwrap().take())
    }

    fn announce(&self, message: &str) -> Result<()> {
        self.announced.lock().unwrap().push(message.to_owned());
        Ok(())
    }
}

/// Notes what was asked, whatever the output is.
#[derive(Clone, Default)]
pub struct FakeSounds(Arc<Mutex<Vec<Cue>>>);

impl FakeSounds {
    pub fn played(&self) -> Vec<Cue> {
        self.0.lock().unwrap().clone()
    }
}

impl Sounds for FakeSounds {
    fn play(&self, cue: Cue) {
        self.0.lock().unwrap().push(cue);
    }
}

#[derive(Clone, Default)]
pub struct FakeStartup(Arc<Mutex<Startup>>);

#[derive(Default)]
struct Startup {
    wanted: bool,
    off_in_system: bool,
}

impl FakeStartup {
    /// The user switches the app off, or on again, in the system's own settings.
    pub fn switch_in_system(&self, on: bool) {
        self.0.lock().unwrap().off_in_system = !on;
    }

    pub fn is_blocked(&self) -> bool {
        let startup = self.0.lock().unwrap();
        startup.wanted && startup.off_in_system
    }
}

impl StartAtLogin for FakeStartup {
    fn set(&self, on: bool) -> Result<()> {
        self.0.lock().unwrap().wanted = on;
        Ok(())
    }

    fn is_set(&self) -> Result<bool> {
        let startup = self.0.lock().unwrap();
        Ok(startup.wanted && !startup.off_in_system)
    }
}

/// Drops "um", and line breaks when asked. Takes ". press enter" at the end for the command. Enough to tell the original from the cleaned text.
#[derive(Clone, Copy, Default)]
pub struct FakeText;

impl TextProcessor for FakeText {
    fn phrases(
        &self,
        dictionary: &[DictionaryEntry],
        _context: &ContextResult,
    ) -> Vec<Private<String>> {
        dictionary.iter().map(|entry| entry.term.clone()).collect()
    }

    fn clean(&self, raw: &Private<String>, options: &CleanOptions) -> Private<String> {
        if options.cleanup == Cleanup::Off {
            return raw.clone();
        }
        let words: Vec<_> = raw.expose().split(' ').filter(|w| *w != "um").collect();
        let text = words.join(" ");
        Private::new(if options.single_line {
            text.replace('\n', " ")
        } else {
            text
        })
    }

    fn before_enter(
        &self,
        raw: &Private<String>,
        _options: &CleanOptions,
    ) -> Option<Private<String>> {
        let before = raw.expose().strip_suffix("press enter")?;
        (before.is_empty() || before.ends_with(". ")).then(|| before.trim_end().into())
    }
}

#[derive(Clone, Default)]
pub struct FakeReporter {
    consent: Arc<Mutex<Consent>>,
    waiting: Arc<Mutex<Vec<CrashReport>>>,
    sent: Arc<Mutex<Vec<SentReport>>>,
}

impl FakeReporter {
    pub fn waiting(&self) -> Vec<CrashReport> {
        self.waiting.lock().unwrap().clone()
    }
}

impl Reporter for FakeReporter {
    fn set_consent(&self, consent: Consent) -> Result<()> {
        *self.consent.lock().unwrap() = consent;
        let waiting = std::mem::take(&mut *self.waiting.lock().unwrap());
        match consent {
            Consent::No => Ok(()),
            _ => waiting
                .into_iter()
                .try_for_each(|report| self.record(report)),
        }
    }

    fn record(&self, report: CrashReport) -> Result<()> {
        match *self.consent.lock().unwrap() {
            Consent::NotAsked => self.waiting.lock().unwrap().push(report),
            Consent::Yes => self
                .sent
                .lock()
                .unwrap()
                .push(SentReport { sent_at: 0, report }),
            Consent::No => {}
        }
        Ok(())
    }

    fn sent(&self) -> Result<Vec<SentReport>> {
        Ok(self.sent.lock().unwrap().clone())
    }
}

/// 16-bit mono WAV. Real enough to play in a window.
#[derive(Clone, Copy, Default)]
pub struct WavCodec;

const WAV_HEADER: usize = 44;

impl AudioCodec for WavCodec {
    fn encode(&self, samples: &[f32]) -> Result<EncodedAudio> {
        let rate = limits::SAMPLE_RATE;
        let data_len = samples.len() as u32 * 2;
        let mut bytes = Vec::with_capacity(WAV_HEADER + data_len as usize);
        bytes.extend(b"RIFF");
        bytes.extend((36 + data_len).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16_u32.to_le_bytes());
        bytes.extend(1_u16.to_le_bytes());
        bytes.extend(1_u16.to_le_bytes());
        bytes.extend(rate.to_le_bytes());
        bytes.extend((rate * 2).to_le_bytes());
        bytes.extend(2_u16.to_le_bytes());
        bytes.extend(16_u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(data_len.to_le_bytes());
        for sample in samples {
            let value = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16;
            bytes.extend(value.to_le_bytes());
        }
        let duration_ms = (samples.len() as u64 * 1000 / u64::from(rate)) as u32;
        Ok(EncodedAudio {
            codec: Codec::Wav,
            duration_ms,
            bytes: Private::new(bytes),
        })
    }

    fn decode(&self, audio: &EncodedAudio) -> Result<Private<Vec<f32>>> {
        let data = audio
            .bytes
            .expose()
            .get(WAV_HEADER..)
            .ok_or(ErrorCode::InvalidInput)?;
        let (samples, _) = data.as_chunks::<2>();
        let samples = samples
            .iter()
            .map(|b| f32::from(i16::from_le_bytes(*b)) / f32::from(i16::MAX));
        Ok(Private::new(samples.collect()))
    }
}
