use std::panic;
use std::sync::Arc;

use loosetype_contracts::{CodeFrame, CodeName, CrashReport, FaultKind};

use crate::reporter::CrashReporter;

/// Records every panic as the place in our code where it happened. `about` fills the fields
/// that describe the app and the computer.
///
/// The report only goes to disk here and is sent with the next one or at the next start. So a
/// panic inside sending cannot set off more sending.
///
/// The previous hook is replaced, not called: it prints the panic message, which can quote
/// user text, to a stream that the system may keep in its log.
pub fn install_panic_hook(reporter: Arc<CrashReporter>, about: CrashReport) {
    panic::set_hook(Box::new(move |info| {
        // Nothing here may panic or wait for a lock that the panicking thread could hold.
        let frame = info.location().and_then(|at| {
            let file = CodeName::parse(&at.file().replace('\\', "/")).ok()?;
            Some(CodeFrame {
                function: None,
                file,
                line: at.line(),
            })
        });
        // A failure has nowhere to go from here.
        let _ = reporter.keep(CrashReport {
            kind: FaultKind::Panic,
            code: None,
            exit_code: None,
            frames: frame.into_iter().collect(),
            ..about.clone()
        });
    }));
}
