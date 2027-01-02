//! The last install that was tried, kept to notice the next time that it did not work.

use std::fs;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// After this many tries a version is only installed when the user asks.
const TRIES: u8 = 2;

#[derive(Serialize, Deserialize)]
struct Attempt {
    from: String,
    to: String,
    tries: u8,
    told: bool,
}

pub struct Attempts {
    file: PathBuf,
    /// The version that is running.
    current: String,
}

impl Attempts {
    pub fn new(file: PathBuf, current: String) -> Self {
        Self { file, current }
    }

    /// Whether `version` failed too often to be tried again by itself.
    pub fn gave_up(&self, version: &str) -> bool {
        self.last()
            .is_some_and(|last| last.to == version && last.tries >= TRIES)
    }

    /// Call before installing: on Windows nothing runs afterwards.
    pub fn note(&self, version: &str) -> io::Result<()> {
        let before = self.last().filter(|last| last.to == version);
        self.save(&Attempt {
            from: self.current.clone(),
            to: version.into(),
            tries: before.map_or(0, |last| last.tries).saturating_add(1),
            told: false,
        })
    }

    /// True once after each try that left the same version running.
    pub fn news_of_failure(&self) -> bool {
        let Some(last) = self.last().filter(|last| !last.told) else {
            return false;
        };
        if let Err(error) = self.save(&Attempt { told: true, ..last }) {
            tracing::warn!(%error, "failed update not marked as told");
        }
        true
    }

    /// `None` also after another version started, which forgets the old try.
    fn last(&self) -> Option<Attempt> {
        let last: Attempt = serde_json::from_slice(&fs::read(&self.file).ok()?).ok()?;
        if last.from == self.current {
            return Some(last);
        }
        // Another try would overwrite it anyway.
        let _ = fs::remove_file(&self.file);
        None
    }

    fn save(&self, attempt: &Attempt) -> io::Result<()> {
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(&self.file, serde_json::to_vec(attempt)?)
    }
}
