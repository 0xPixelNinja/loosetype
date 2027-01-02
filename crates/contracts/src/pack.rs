use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{EngineId, Error, ErrorCode, LanguageTag, ModelChoice, PackId, Result, Sender};

pub const MANIFEST_VERSION: u16 = 1;

/// The list of language packs that ships with the app. JSON, checked against
/// `schemas/pack-manifest.v1.schema.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PackManifest {
    pub schema_version: u16,
    /// Goes up with every published list. An older list never replaces a newer one.
    pub revision: u32,
    pub packs: Vec<Pack>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PackKind {
    /// Turns speech into text.
    Speech,
    /// Files that other packs share, such as voice detection. Never shown to the user.
    Helper,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Pack {
    #[cfg_attr(test, schemars(with = "String"))]
    pub id: PackId,
    pub version: String,
    pub kind: PackKind,
    #[cfg_attr(test, schemars(with = "String"))]
    pub engine: EngineId,
    pub min_engine_version: String,
    #[cfg_attr(test, schemars(with = "Vec<String>"))]
    pub languages: Vec<LanguageTag>,
    /// Helper packs that must be installed too.
    #[cfg_attr(test, schemars(with = "Vec<String>"))]
    pub requires: Vec<PackId>,
    pub files: Vec<PackFile>,
    /// Peak memory while transcribing.
    pub memory_mb: u32,
    /// An SPDX expression.
    pub licence: String,
    /// The credit line to show, when the licence asks for one.
    pub credit: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Compression {
    None,
    Gzip,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PackFile {
    /// What the file is to its engine, such as `model`, `tokens` or `vad`.
    pub role: String,
    /// Relative, with forward slashes, inside the pack folder.
    pub path: String,
    /// Tried in order. Each one names a fixed version, never a branch.
    pub urls: Vec<String>,
    pub compression: Compression,
    pub download: FileCheck,
    pub installed: FileCheck,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FileCheck {
    pub bytes: u64,
    /// 64 lower-case hex digits.
    pub sha256: String,
}

impl PackManifest {
    pub fn from_json(text: &str) -> Result<Self> {
        #[derive(Deserialize)]
        struct Header {
            schema_version: u16,
        }
        let invalid = |e| Error::with_detail(ErrorCode::InvalidInput, e);
        let header: Header = serde_json::from_str(text).map_err(invalid)?;
        if header.schema_version != MANIFEST_VERSION {
            return Err(ErrorCode::PackTooNew.into());
        }
        let manifest: Self = serde_json::from_str(text).map_err(invalid)?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<()> {
        let fail = |what: String| Err(Error::with_detail(ErrorCode::InvalidInput, what));
        let helpers: HashSet<_> = self
            .packs
            .iter()
            .filter(|p| p.kind == PackKind::Helper)
            .map(|p| &p.id)
            .collect();
        let mut seen = HashSet::new();
        for pack in &self.packs {
            let id = &pack.id;
            if !is_slug(&id.0) || !is_slug(&pack.version) || !seen.insert(id) {
                return fail(format!("{id}: bad or repeated id or version"));
            }
            if pack.files.is_empty() || pack.languages.is_empty() != (pack.kind == PackKind::Helper)
            {
                return fail(format!("{id}: files or languages do not fit its kind"));
            }
            if !licence_may_ship(&pack.licence) {
                return fail(format!("{id}: licence {}", pack.licence));
            }
            if let Some(missing) = pack.requires.iter().find(|r| !helpers.contains(r)) {
                return fail(format!("{id}: needs unknown helper {missing}"));
            }
            let mut paths = HashSet::new();
            for file in &pack.files {
                if !is_safe_path(&file.path) || !paths.insert(&file.path) {
                    return fail(format!("{id}: path {}", file.path));
                }
                if file.urls.is_empty() || !file.urls.iter().all(|u| is_fixed_url(u)) {
                    return fail(format!("{id}: address of {}", file.path));
                }
                if !file.download.is_valid() || !file.installed.is_valid() {
                    return fail(format!("{id}: size or hash of {}", file.path));
                }
            }
        }
        Ok(())
    }
}

impl Pack {
    pub fn download_bytes(&self) -> u64 {
        self.files.iter().map(|f| f.download.bytes).sum()
    }

    pub fn supports(&self, language: &LanguageTag) -> bool {
        self.languages
            .iter()
            .any(|l| l == language || l.as_str() == language.primary())
    }
}

impl FileCheck {
    fn is_valid(&self) -> bool {
        self.bytes > 0
            && self.sha256.len() == 64
            && self
                .sha256
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    }
}

fn is_slug(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && !text.starts_with('.')
        && text
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_'))
}

fn is_safe_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\\', ':'])
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

fn is_fixed_url(url: &str) -> bool {
    url.starts_with("https://")
        && !["/resolve/main/", "/resolve/master/", "/releases/latest/"]
            .iter()
            .any(|moving| url.contains(moving))
}

/// Refuses non-commercial, no-derivatives, GPL and unknown licences.
fn licence_may_ship(licence: &str) -> bool {
    const ALLOWED: [&str; 7] = [
        "Apache-2.0",
        "MIT",
        "BSD-2-Clause",
        "BSD-3-Clause",
        "CC-BY-4.0",
        "CC0-1.0",
        "ISC",
    ];
    licence.split(" AND ").all(|part| ALLOWED.contains(&part))
}

/// A pack on disk whose hashes were checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledPack {
    pub pack: Pack,
    pub dir: PathBuf,
    /// Every file the engine needs, helper packs included.
    pub files: Vec<EngineFile>,
    pub verified_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct EngineFile {
    pub role: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PackStatus {
    Available,
    Waiting,
    Downloading {
        done_bytes: u64,
        total_bytes: u64,
    },
    Checking,
    /// The part already downloaded is kept and used again.
    Stopped {
        code: ErrorCode,
        percent: u8,
        /// It was cut off and goes on by itself.
        retrying: bool,
    },
    Installed {
        update_available: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PackProgress {
    pub id: PackId,
    pub status: PackStatus,
}

pub trait PackManager: Send + Sync {
    /// Works offline.
    fn catalog(&self) -> Vec<Pack>;
    fn status(&self, id: &PackId) -> Result<PackStatus>;
    /// The best pack for these languages on a computer with this much memory.
    fn recommend(&self, languages: &[LanguageTag], memory_mb: u64) -> Vec<PackId>;
    /// Queues a download with its helpers and returns. Each change of status goes to `progress`.
    fn install(&self, id: &PackId, progress: Sender<PackProgress>) -> Result<()>;
    /// Stops a download for good: it does not go on by itself.
    fn cancel(&self, id: &PackId) -> Result<()>;
    /// Queues every download that the last run was cut off in.
    fn resume(&self, progress: Sender<PackProgress>) -> Result<()>;
    /// Installs from a file the user picked. The same hashes apply.
    fn import(&self, file: &Path) -> Result<PackId>;
    /// Helpers go with the last pack that needs them.
    fn remove(&self, id: &PackId) -> Result<()>;
    /// A listed pack with the files of its helpers, when all of them are installed and intact.
    fn installed(&self, id: &PackId) -> Option<InstalledPack>;
    /// The installed pack to use. `LanguageMissing` when there is none.
    fn resolve(&self, languages: &[LanguageTag], choice: &ModelChoice) -> Result<InstalledPack>;
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = include_str!("../fixtures/pack-manifest.json");

    fn example() -> PackManifest {
        PackManifest::from_json(EXAMPLE).unwrap()
    }

    #[test]
    fn example_survives_a_round_trip() {
        let text = serde_json::to_string(&example()).unwrap();
        assert_eq!(PackManifest::from_json(&text).unwrap(), example());
    }

    #[test]
    fn published_schema_is_current() {
        let schema =
            serde_json::to_string_pretty(&schemars::schema_for!(PackManifest)).unwrap() + "\n";
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("schemas/pack-manifest.v1.schema.json");
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            std::fs::write(&path, &schema).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(path).unwrap(),
            schema,
            "run `just generate`"
        );
    }

    #[test]
    fn refuses_unsafe_or_unshippable_packs() {
        let broken: [fn(&mut PackManifest); 9] = [
            |m| m.packs[1].licence = "CC-BY-NC-4.0".into(),
            |m| m.packs[1].licence = "GPL-3.0-or-later".into(),
            |m| m.packs[1].files[0].path = "../escape".into(),
            |m| m.packs[1].files[0].path = "C:/escape".into(),
            |m| m.packs[1].files[0].urls[0] = "https://example.org/resolve/main/a.gz".into(),
            |m| m.packs[1].files[0].urls[0] = "http://example.org/a.gz".into(),
            |m| m.packs[1].files[0].download.sha256 = "abc".into(),
            |m| m.packs[1].requires = vec!["nothing".into()],
            |m| m.packs[1].id = m.packs[0].id.clone(),
        ];
        for (index, change) in broken.iter().enumerate() {
            let mut manifest = example();
            change(&mut manifest);
            assert!(manifest.validate().is_err(), "case {index}");
        }
    }

    #[test]
    fn refuses_a_newer_manifest() {
        let text = EXAMPLE.replace("\"schema_version\": 1", "\"schema_version\": 2");
        assert_eq!(
            PackManifest::from_json(&text).unwrap_err().code,
            ErrorCode::PackTooNew
        );
    }
}
