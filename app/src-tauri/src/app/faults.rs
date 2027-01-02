//! Builds crash reports from the few facts they may hold.

use std::sync::{Arc, Mutex, PoisonError};

use loosetype_contracts::*;

/// The facts about this app and computer that every report carries.
#[derive(Clone)]
pub struct Computer {
    pub app_version: CodeName,
    pub system_version: CodeName,
    pub architecture: CodeName,
}

pub struct Faults {
    reporter: Arc<dyn Reporter>,
    blank: Mutex<CrashReport>,
}

impl Faults {
    pub fn new(reporter: Arc<dyn Reporter>, blank: CrashReport) -> Self {
        Self {
            reporter,
            blank: Mutex::new(blank),
        }
    }

    pub fn set_language(&self, language: LanguageTag) {
        self.blank
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .interface_language = language;
    }

    pub fn engine(&self, pack: &Pack, code: ErrorCode) {
        let recorded = self.reporter.record(CrashReport {
            kind: FaultKind::EngineExit,
            code: Some(code),
            engine: Some(pack.engine.clone()),
            pack: Some(pack.id.clone()),
            ..self.blank()
        });
        if let Err(error) = recorded {
            tracing::warn!(code = %error.code, "crash report not kept");
        }
    }

    pub fn screen(&self, fault: ScreenFault) -> Result<()> {
        let mut frames = fault.frames;
        if frames.is_empty() {
            frames.push(CodeFrame {
                function: None,
                file: fault.component,
                line: 0,
            });
        }
        self.reporter.record(CrashReport {
            kind: FaultKind::Screen,
            frames,
            ..self.blank()
        })
    }

    fn blank(&self) -> CrashReport {
        self.blank
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// A report with only what is the same in all of them.
pub fn blank(computer: &Computer, interface_language: LanguageTag) -> CrashReport {
    CrashReport {
        kind: FaultKind::Panic,
        code: None,
        frames: Vec::new(),
        app_version: computer.app_version.clone(),
        platform: Platform::current(),
        system_version: computer.system_version.clone(),
        architecture: computer.architecture.clone(),
        interface_language,
        engine: None,
        pack: None,
        exit_code: None,
    }
}
