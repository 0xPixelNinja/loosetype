use std::fmt;

use serde::{Deserialize, Serialize};
use specta::Type;

/// Anything the user said, typed or had on screen. It can be stored and sent to our own
/// windows, but it cannot be printed.
///
/// ```compile_fail
/// println!("{}", loosetype_contracts::Private::new("secret"));
/// ```
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(transparent)]
pub struct Private<T>(T);

impl<T> Private<T> {
    pub fn new(value: T) -> Self {
        Self(value)
    }

    /// The only way to the value. Never pass the result to a log, an error or a report.
    pub fn expose(&self) -> &T {
        &self.0
    }

    pub fn into_inner(self) -> T {
        self.0
    }
}

impl From<&str> for Private<String> {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl<T> fmt::Debug for Private<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[private]")
    }
}
