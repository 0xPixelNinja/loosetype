use std::sync::{Arc, Mutex};

use loosetype_contracts::*;

/// The rest of the computer: the window in front, its text, the clipboard and the permissions.
/// Clones share one desktop.
#[derive(Clone)]
pub struct FakeDesktop(Arc<Mutex<Desktop>>);

struct Desktop {
    front: Target,
    context: ContextResult,
    grants: Vec<(Capability, Grant)>,
    requested: Vec<Capability>,
    evidence: Delivery,
    typed: Vec<(Option<u64>, Private<String>)>,
    /// The windows in which Enter was pressed, and how many texts had been typed by then.
    enters: Vec<(Option<u64>, usize)>,
    clipboard: Option<Private<String>>,
}

impl Default for FakeDesktop {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Desktop {
            front: Self::window(1),
            context: ContextResult::Unavailable,
            grants: Vec::new(),
            requested: Vec::new(),
            evidence: Delivery::Read,
            typed: Vec::new(),
            enters: Vec::new(),
            clipboard: None,
        })))
    }
}

impl FakeDesktop {
    pub fn window(number: u64) -> Target {
        Target {
            app_id: Some(Private::new(format!("org.example.app{number}"))),
            app_name: Some(Private::new(format!("App {number}"))),
            window: Some(number),
            field: Some(number),
            editable: Known::Yes,
            password: Known::No,
            ..Target::default()
        }
    }

    pub fn focus(&self, target: Target) {
        self.0.lock().unwrap().front = target;
    }

    pub fn set_context(&self, context: ContextResult) {
        self.0.lock().unwrap().context = context;
    }

    pub fn set_grant(&self, capability: Capability, grant: Grant) {
        let mut desktop = self.0.lock().unwrap();
        desktop.grants.retain(|(c, _)| *c != capability);
        desktop.grants.push((capability, grant));
    }

    /// What a paste can prove from now on.
    pub fn set_evidence(&self, evidence: Delivery) {
        self.0.lock().unwrap().evidence = evidence;
    }

    /// Everything that reached a window, with the window's number.
    pub fn typed(&self) -> Vec<(Option<u64>, Private<String>)> {
        self.0.lock().unwrap().typed.clone()
    }

    pub fn enters(&self) -> Vec<(Option<u64>, usize)> {
        self.0.lock().unwrap().enters.clone()
    }

    pub fn clipboard(&self) -> Option<Private<String>> {
        self.0.lock().unwrap().clipboard.clone()
    }

    pub fn requested(&self) -> Vec<Capability> {
        self.0.lock().unwrap().requested.clone()
    }
}

impl TargetProbe for FakeDesktop {
    fn snapshot(&self) -> Target {
        self.0.lock().unwrap().front.clone()
    }

    fn is_same(&self, target: &Target) -> SameTarget {
        match (self.0.lock().unwrap().front.window, target.window) {
            (Some(now), Some(then)) if now == then => SameTarget::Same,
            (Some(_), Some(_)) => SameTarget::Changed,
            _ => SameTarget::Unknown,
        }
    }
}

impl TextDelivery for FakeDesktop {
    fn deliver(&self, text: &Private<String>, to: &Target, mode: DeliverMode) -> Delivery {
        let same = self.is_same(to);
        let mut desktop = self.0.lock().unwrap();
        let mode = match mode {
            DeliverMode::CopyOnly { .. } => mode,
            _ if same != SameTarget::Same => DeliverMode::CopyOnly {
                reason: CopyReason::WindowChanged,
            },
            _ if desktop.front.password == Known::Yes => DeliverMode::CopyOnly {
                reason: CopyReason::PasswordField,
            },
            _ => mode,
        };
        if let DeliverMode::CopyOnly { reason } = mode {
            desktop.clipboard = Some(text.clone());
            return Delivery::CopiedOnly { reason };
        }
        if desktop.evidence.is_typed() {
            desktop.typed.push((to.window, text.clone()));
        } else if desktop.evidence.leaves_text_on_clipboard() {
            desktop.clipboard = Some(text.clone());
        }
        desktop.evidence
    }

    fn press_enter(&self, to: &Target) -> bool {
        let mut desktop = self.0.lock().unwrap();
        let front = &desktop.front;
        let same = front.window == to.window && front.field.is_some() && front.field == to.field;
        if !same || front.password == Known::Yes {
            return false;
        }
        let typed = desktop.typed.len();
        desktop.enters.push((to.window, typed));
        true
    }
}

impl ContextReader for FakeDesktop {
    fn read(&self, target: &Target, _deadline_ms: u32) -> ContextResult {
        if target.password == Known::Yes {
            return ContextResult::Skipped {
                reason: SkipReason::PasswordField,
            };
        }
        self.0.lock().unwrap().context.clone()
    }
}

impl Permissions for FakeDesktop {
    fn check(&self, capability: Capability, _app: Option<&Private<String>>) -> Grant {
        let desktop = self.0.lock().unwrap();
        let set = desktop.grants.iter().find(|(c, _)| *c == capability);
        set.map_or(Grant::Granted, |(_, grant)| grant.clone())
    }

    fn request(&self, capability: Capability) -> Result<()> {
        self.0.lock().unwrap().requested.push(capability);
        Ok(())
    }

    fn open_settings(&self, capability: Capability) -> Result<()> {
        self.request(capability)
    }
}
