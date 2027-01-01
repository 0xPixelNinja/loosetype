//! Parakeet TDT 0.6B v3 through sherpa-onnx.
//!
//! Phrases are not used: sherpa-onnx can only prefer words for this model with a BPE vocabulary
//! file, which the model does not come with.

use std::path::PathBuf;

use loosetype_contracts::limits::SAMPLE_RATE;
use loosetype_contracts::{EngineFile, ErrorCode, LanguageTag, Result};
use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig};

/// More threads add little on the computers this runs on, and take them from other programs.
const DEFAULT_THREADS: u16 = 4;

/// A tenth of a second, too short for any word. With no samples at all the library aborts.
const SHORTEST: usize = SAMPLE_RATE as usize / 10;

/// Silence added before and after each piece. Without it the model loses words at an abrupt
/// start or end.
const EDGE: usize = SAMPLE_RATE as usize / 4;

/// From the model card. The model does not say which one it heard.
const LANGUAGES: [&str; 25] = [
    "bg", "cs", "da", "de", "el", "en", "es", "et", "fi", "fr", "hr", "hu", "it", "lt", "lv", "mt",
    "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sv", "uk",
];

pub struct Parakeet(OfflineRecognizer);

impl Parakeet {
    /// The roles are `encoder`, `decoder`, `joiner` and `tokens`. The encoder's weights file must
    /// lie next to it, under the name the model gives it.
    pub fn load(files: &[EngineFile], threads: u16) -> Result<Self> {
        let path = |role: &str| -> Result<Option<String>> {
            files
                .iter()
                .find(|f| f.role == role)
                .map(|f| &f.path)
                // The library ends the process on a file it cannot open.
                .filter(|path| path.metadata().is_ok_and(|m| m.is_file() && m.len() > 0))
                .and_then(|path: &PathBuf| path.to_str())
                .map(|path| Some(path.to_owned()))
                .ok_or(ErrorCode::PackDamaged.into())
        };
        let mut config = OfflineRecognizerConfig::default();
        config.model_config.transducer = OfflineTransducerModelConfig {
            encoder: path("encoder")?,
            decoder: path("decoder")?,
            joiner: path("joiner")?,
        };
        config.model_config.tokens = path("tokens")?;
        config.model_config.model_type = Some("nemo_transducer".to_owned());
        config.model_config.num_threads = i32::from(thread_count(threads));
        OfflineRecognizer::create(&config)
            .map(Self)
            .ok_or(ErrorCode::PackDamaged.into())
    }

    /// Empty when it heard no words.
    pub fn recognize(&self, samples: &[f32]) -> Result<String> {
        if samples.len() < SHORTEST {
            return Ok(String::new());
        }
        let stream = self.0.create_stream();
        let mut padded = vec![0.0; EDGE];
        padded.extend_from_slice(samples);
        padded.resize(padded.len() + EDGE, 0.0);
        stream.accept_waveform(SAMPLE_RATE as i32, &padded);
        self.0.decode(&stream);
        let result = stream.get_result().ok_or(ErrorCode::Internal)?;
        Ok(result.text.trim().to_owned())
    }
}

pub fn supports(language: &LanguageTag) -> bool {
    LANGUAGES.contains(&language.primary())
}

/// Zero leaves the choice to the engine. More threads than processors only slows it down.
fn thread_count(asked: u16) -> u16 {
    let processors = std::thread::available_parallelism()
        .map_or(1, |n| u16::try_from(n.get()).unwrap_or(u16::MAX));
    let wanted = if asked == 0 { DEFAULT_THREADS } else { asked };
    wanted.min(processors)
}
