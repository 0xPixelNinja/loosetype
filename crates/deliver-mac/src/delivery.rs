//! Leaving the text on the clipboard for the user to paste.

use std::sync::{Mutex, PoisonError};

use loosetype_contracts::{
    AppKind, DeliverMode, Delivery, ErrorCode, Private, Target, TargetProbe, TextDelivery,
};
use objc2::rc::autoreleasepool;
use objc2_app_kit::NSPasteboard;

use crate::clipboard;
use crate::policy::copy_reason;
use crate::probe::{MacProbe, secure_input};
use crate::text::prepare;

#[derive(Debug, Default)]
pub struct MacDelivery {
    /// Clearing and writing are separate steps that must not mix.
    one_at_a_time: Mutex<()>,
}

impl TextDelivery for MacDelivery {
    fn deliver(&self, text: &Private<String>, to: &Target, mode: DeliverMode) -> Delivery {
        let _turn = self
            .one_at_a_time
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let now = MacProbe.snapshot();
        // The user may paste into either app.
        let terminal = now.kind == AppKind::Terminal || to.kind == AppKind::Terminal;
        let text = Private::new(prepare(text.expose(), terminal));
        if text.expose().is_empty() {
            return Delivery::Failed {
                code: ErrorCode::InvalidInput,
            };
        }
        let reason = copy_reason(mode, MacProbe.is_same(to), secure_input());
        let copied =
            autoreleasepool(|_| clipboard::copy(&NSPasteboard::generalPasteboard(), text.expose()));
        if copied {
            Delivery::CopiedOnly { reason }
        } else {
            Delivery::Failed {
                code: ErrorCode::ClipboardUnavailable,
            }
        }
    }
}
