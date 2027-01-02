use std::time::{Duration, Instant};

use loosetype_contracts::{
    AppKind, ContextReader, ContextResult, Known, SkipReason, Target, limits,
};

use crate::pool::{Miss, Pool};
use crate::uia::{Uia, start_ui_automation};

/// One thread at work and three that an app has not yet let go.
const THREADS: usize = 4;

/// Reads through UI Automation, on threads of its own.
pub struct WindowsContextReader {
    pool: Pool<Instant, ContextResult>,
}

impl WindowsContextReader {
    pub fn new() -> Self {
        start_ui_automation();
        let pool = Pool::new(THREADS, || {
            let mut uia = Uia::new().ok();
            Box::new(move |until| {
                if uia.is_none() {
                    uia = Uia::new()
                        .inspect_err(|error| {
                            tracing::warn!(code = error.code().0, "UI Automation did not start");
                        })
                        .ok();
                }
                uia.as_ref()
                    .map_or(ContextResult::Unavailable, |uia| uia.read_focused(until))
            })
        });
        Self { pool }
    }
}

impl Default for WindowsContextReader {
    fn default() -> Self {
        Self::new()
    }
}

impl ContextReader for WindowsContextReader {
    fn read(&self, target: &Target, deadline_ms: u32) -> ContextResult {
        if let Some(refusal) = refusal(target) {
            return refusal;
        }
        let wait = Duration::from_millis(deadline_ms.min(limits::CONTEXT_DEADLINE_MS).into());
        match self.pool.run(Instant::now() + wait, wait) {
            Ok(result) => result,
            Err(Miss::Late) => {
                tracing::debug!("no text near the cursor in time");
                ContextResult::TimedOut
            }
            Err(Miss::Gone) => {
                tracing::warn!("the thread reading near the cursor is gone");
                ContextResult::Unavailable
            }
        }
    }
}

/// What is known about the window already is enough to leave it alone.
fn refusal(target: &Target) -> Option<ContextResult> {
    let reason = if target.password == Known::Yes {
        SkipReason::PasswordField
    } else if target.kind == AppKind::Terminal {
        SkipReason::Terminal
    } else if target.kind == AppKind::PasswordManager {
        SkipReason::PasswordManager
    } else if target.elevated {
        SkipReason::NoAccess
    } else {
        return target
            .app_id
            .is_none()
            .then_some(ContextResult::Unavailable);
    };
    Some(ContextResult::Skipped { reason })
}

#[cfg(test)]
mod tests;
