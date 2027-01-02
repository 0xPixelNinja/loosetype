//! Opens the store, and asks the user what to do when it cannot be opened. Also tells the user
//! when the app cannot start or an update failed.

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
        if code != ErrorCode::StorageFailed {
            give_up(problem, texts);
            return None;
        }
        let start_new = texts.get("start_new").to_owned();
        let buttons = MessageButtons::OkCancelCustom(texts.get("quit").into(), start_new.clone());
        // Quit is the button that Enter presses.
        if warning(problem, texts).set_buttons(buttons).show()
            != MessageDialogResult::Custom(start_new)
        {
            return None;
        }
        if let Err(error) = SqliteStore::set_aside(dir) {
            tracing::error!(code = %error.code, "the old history was not set aside");
            return None;
        }
    }
}

/// Says why the app has to end. Blocks until the user has answered.
pub fn give_up(problem: &str, texts: &Texts) {
    let quit = MessageButtons::OkCustom(texts.get("quit").into());
    warning(problem, texts).set_buttons(quit).show();
}

/// Blocks until the user has answered. True when they want the releases page.
pub fn update_failed(texts: &Texts) -> bool {
    let open = texts.get("open_page").to_owned();
    // Close is the button that Enter presses: the user may be typing when this comes up.
    let buttons = MessageButtons::OkCancelCustom(texts.get("close").into(), open.clone());
    warning("not_updated", texts).set_buttons(buttons).show() == MessageDialogResult::Custom(open)
}

fn warning(problem: &str, texts: &Texts) -> MessageDialog {
    MessageDialog::new()
        .set_level(MessageLevel::Warning)
        .set_title("Loosetype")
        .set_description(format!(
            "{}\n\n{}",
            texts.get(problem),
            texts.get(&format!("{problem}_help"))
        ))
}
