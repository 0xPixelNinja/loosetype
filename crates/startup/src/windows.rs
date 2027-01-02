//! The user's `Run` key, and the separate switch Windows keeps beside it.

use std::path::PathBuf;

use loosetype_contracts::{Error, ErrorCode, Result, StartAtLogin};
use windows_registry::{CURRENT_USER, Key};

use crate::entry;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
/// The installer removes the value with the product's name when the app is uninstalled.
const NAME: &str = "Loosetype";
/// `ERROR_FILE_NOT_FOUND` as an `HRESULT`.
const NOT_FOUND: i32 = 0x8007_0002_u32 as i32;

pub struct SystemStartup {
    run: String,
    approved: String,
    program: Option<PathBuf>,
}

impl SystemStartup {
    /// Starts the program that is running now.
    pub fn new() -> Self {
        Self {
            run: RUN.into(),
            approved: APPROVED.into(),
            program: std::env::current_exe().ok(),
        }
    }

    fn command(&self) -> Result<String> {
        let program = self.program.as_deref();
        program
            .map(entry::command)
            .ok_or_else(|| Error::new(ErrorCode::Internal))
    }

    fn write(&self) -> Result<()> {
        let command = self.command()?;
        CURRENT_USER
            .create(&self.run)
            .and_then(|key| key.set_string(NAME, &command))
            .map_err(failed)
    }
}

impl Default for SystemStartup {
    fn default() -> Self {
        Self::new()
    }
}

impl StartAtLogin for SystemStartup {
    fn set(&self, on: bool) -> Result<()> {
        if on {
            return self.write();
        }
        // The system's switch stays as the user left it.
        let removed = CURRENT_USER
            .create(&self.run)
            .and_then(|key| key.remove_value(NAME));
        optional(removed).map(drop)
    }

    fn is_set(&self) -> Result<bool> {
        let Some(command) = read(&self.run, |key| key.get_string(NAME))? else {
            return Ok(false);
        };
        // An update or a move can leave the entry pointing at nothing. Writing it again does
        // not switch anything on: the entry is there, and the system's switch is not touched.
        if entry::program(&command).is_some_and(|program| !program.exists()) {
            self.write()?;
        }
        let approved = read(&self.approved, |key| key.get_bytes(NAME))?;
        Ok(entry::allowed(approved.as_deref()))
    }
}

/// `None` when the key or the value is not there.
fn read<T>(
    path: &str,
    value: impl FnOnce(&Key) -> windows_registry::Result<T>,
) -> Result<Option<T>> {
    optional(CURRENT_USER.open(path).and_then(|key| value(&key)))
}

fn optional<T>(result: windows_registry::Result<T>) -> Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.code().0 == NOT_FOUND => Ok(None),
        Err(error) => Err(failed(error)),
    }
}

fn failed(error: impl std::fmt::Display) -> Error {
    Error::with_detail(ErrorCode::Internal, error)
}

#[cfg(test)]
mod tests;
