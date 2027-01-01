//! What may be read, decided over a small interface so that it can be tested anywhere.

use crate::text;

/// What is read. Any other role is an unknown field, and web areas are whole pages.
const TEXT_ROLES: [&str; 3] = ["AXTextField", "AXTextArea", "AXComboBox"];
const SECURE_SUBROLE: &str = "AXSecureTextField";

/// Why a question to the other app has no answer.
#[derive(Clone, Copy)]
pub(crate) enum Fault {
    /// The element does not have this.
    Absent,
    Failed,
    NoAccess,
    TimedOut,
}

/// A range in UTF-16 units, as the system counts text.
#[derive(Clone, Copy)]
pub(crate) struct Span {
    pub start: usize,
    pub length: usize,
}

/// The element with keyboard focus.
pub(crate) trait Field {
    fn role(&self) -> Result<String, Fault>;
    fn subrole(&self) -> Result<String, Fault>;
    fn selection(&self) -> Result<Span, Fault>;
    /// UTF-16 units in the whole field.
    fn length(&self) -> Result<usize, Fault>;
    fn text_in(&self, span: Span) -> Result<Vec<u16>, Fault>;
    /// The whole text, `Absent` when it is longer than `max` units.
    fn value(&self, max: usize) -> Result<Vec<u16>, Fault>;
}

pub(crate) trait System {
    type Field: Field;
    /// Some app has asked the system to hide typing, as password fields do.
    fn secure_input(&self) -> bool;
    fn trusted(&self) -> bool;
    fn focused(&self, app_id: &str) -> Result<Self::Field, Fault>;
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum App {
    Readable,
    Terminal,
    PasswordManager,
}

pub(crate) struct Request {
    pub app_id: Option<String>,
    pub app: App,
    pub password_field: bool,
    pub chars_each_side: usize,
}

/// Holds user text, so it has no debug output outside tests.
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) enum Outcome {
    Text {
        before: String,
        selected: String,
        after: String,
    },
    PasswordField,
    Terminal,
    PasswordManager,
    UnknownField,
    NoAccess,
    Unavailable,
    TimedOut,
}

impl From<Fault> for Outcome {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Absent | Fault::Failed => Self::Unavailable,
            Fault::NoAccess => Self::NoAccess,
            Fault::TimedOut => Self::TimedOut,
        }
    }
}

pub(crate) fn read(system: &impl System, request: &Request) -> Outcome {
    if request.password_field || system.secure_input() {
        return Outcome::PasswordField;
    }
    match request.app {
        App::Terminal => return Outcome::Terminal,
        App::PasswordManager => return Outcome::PasswordManager,
        App::Readable => {}
    }
    if !system.trusted() {
        return Outcome::NoAccess;
    }
    let Some(app_id) = &request.app_id else {
        return Outcome::Unavailable;
    };
    let outcome = system
        .focused(app_id)
        .map_err(Outcome::from)
        .and_then(|field| read_field(&field, request.chars_each_side));
    // A password prompt can open while the text is being read.
    if system.secure_input() {
        return Outcome::PasswordField;
    }
    outcome.unwrap_or_else(|stop| stop)
}

fn read_field(field: &impl Field, chars: usize) -> Result<Outcome, Outcome> {
    let role = match field.role() {
        Ok(role) => role,
        Err(Fault::Absent) => return Err(Outcome::UnknownField),
        Err(fault) => return Err(fault.into()),
    };
    // Only "has none" lets us go on: after any other failure it could be a password field.
    match field.subrole() {
        Ok(subrole) if subrole == SECURE_SUBROLE => return Err(Outcome::PasswordField),
        Ok(_) | Err(Fault::Absent) => {}
        Err(fault) => return Err(fault.into()),
    }
    if !TEXT_ROLES.contains(&role.as_str()) {
        return Err(Outcome::UnknownField);
    }
    let [before, selected, after] = text::around(field, field.selection()?, chars)?;
    Ok(Outcome::Text {
        before: text::last_chars(&before, chars),
        selected: text::first_chars(&selected, chars),
        after: text::first_chars(&after, chars),
    })
}

#[cfg(test)]
#[path = "policy_tests.rs"]
mod tests;
