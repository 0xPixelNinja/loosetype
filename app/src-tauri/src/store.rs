//! Opens the store, and asks the user what to do when it cannot be opened.

use std::path::Path;
use std::sync::Arc;

use loosetype_contracts::{AudioCodec, ErrorCode};
use loosetype_store::SqliteStore;
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};

use crate::app::texts::Texts;

/// `None` when the app has to end. Blocks until the user has answered.
pub fn open(dir: &Path, codec: &Arc<dyn AudioCodec>, texts: &Texts) -> Option<SqliteStore> {
    loop {
        let code = match SqliteStore::open(dir, Arc::clone(codec)) {
            Ok(store) => return Some(store),
            Err(error) => error.code,
        };
        tracing::error!(%code, "history not opened");
        let problem = match code {
            ErrorCode::StorageFailed => "damaged",
            ErrorCode::StorageTooNew => "too_new",
            ErrorCode::DiskFull => "disk_full",
            _ => "no_start",
        };
        let dialog = MessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title("Loosetype")
            .set_description(format!(
                "{}\n\n{}",
                texts.get(problem),
                texts.get(&format!("{problem}_help"))
            ));
        if code != ErrorCode::StorageFailed {
            let quit = MessageButtons::OkCustom(texts.get("quit").into());
            dialog.set_buttons(quit).show();
            return None;
        }
        let start_new = texts.get("start_new").to_owned();
        let buttons = MessageButtons::OkCancelCustom(texts.get("quit").into(), start_new.clone());
        // Quit is the button that Enter presses.
        if dialog.set_buttons(buttons).show() != MessageDialogResult::Custom(start_new) {
            return None;
        }
        if let Err(error) = SqliteStore::set_aside(dir) {
            tracing::error!(code = %error.code, "the old history was not set aside");
            return None;
        }
    }
}
