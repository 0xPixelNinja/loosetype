use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{Error, ErrorCode, Result};

/// Data that outlives one run of the app. Raise `VERSION` when an older app could misread it.
pub trait Versioned: Serialize + DeserializeOwned {
    const VERSION: u16;

    /// Brings data written by an older version up to date.
    fn upgrade(_from: u16, data: Value) -> Value {
        data
    }

    fn to_json(&self) -> Result<String> {
        serde_json::to_string(&Envelope {
            schema_version: Self::VERSION,
            data: self,
        })
        .map_err(|e| Error::with_detail(ErrorCode::Internal, e))
    }

    fn from_json(text: &str) -> Result<Self> {
        let invalid = |e| Error::with_detail(ErrorCode::StorageFailed, e);
        let stored: Envelope<Value> = serde_json::from_str(text).map_err(invalid)?;
        if stored.schema_version > Self::VERSION {
            return Err(ErrorCode::StorageTooNew.into());
        }
        serde_json::from_value(Self::upgrade(stored.schema_version, stored.data)).map_err(invalid)
    }
}

#[derive(Serialize, Deserialize)]
struct Envelope<T> {
    schema_version: u16,
    data: T,
}
