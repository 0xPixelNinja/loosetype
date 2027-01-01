use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{Consent, EngineId, Error, ErrorCode, LanguageTag, PackId, Platform, Result};

/// A name from our own code: a component, a file or a function. It refuses spaces and anything
/// long, so a sentence cannot travel in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(try_from = "String", into = "String")]
#[specta(type = String)]
pub struct CodeName(String);

impl CodeName {
    pub fn parse(name: &str) -> Result<Self> {
        let valid = (1..=120).contains(&name.len())
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-./:<>".contains(&b));
        if valid {
            Ok(Self(name.to_owned()))
        } else {
            Err(ErrorCode::InvalidInput.into())
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for CodeName {
    type Error = Error;

    fn try_from(value: String) -> Result<Self> {
        Self::parse(&value)
    }
}

impl From<CodeName> for String {
    fn from(value: CodeName) -> Self {
        value.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CodeFrame {
    pub function: Option<CodeName>,
    pub file: CodeName,
    pub line: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum FaultKind {
    Panic,
    EngineExit,
    Screen,
    Error,
}

/// An error in one of the screens. There is no field for a message, on purpose.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ScreenFault {
    pub component: CodeName,
    pub frames: Vec<CodeFrame>,
}

/// The complete list of what a crash report may hold.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CrashReport {
    pub kind: FaultKind,
    pub code: Option<ErrorCode>,
    pub frames: Vec<CodeFrame>,
    pub app_version: CodeName,
    pub platform: Platform,
    pub system_version: CodeName,
    pub architecture: CodeName,
    pub interface_language: LanguageTag,
    pub engine: Option<EngineId>,
    pub pack: Option<PackId>,
    pub exit_code: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct SentReport {
    pub sent_at: i64,
    pub report: CrashReport,
}

pub trait Reporter: Send + Sync {
    /// `No` takes effect at once and deletes waiting reports. Before an answer, reports wait on
    /// disk and nothing is sent.
    fn set_consent(&self, consent: Consent) -> Result<()>;
    fn record(&self, report: CrashReport) -> Result<()>;
    fn sent(&self) -> Result<Vec<SentReport>>;
}
