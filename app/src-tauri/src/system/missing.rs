//! Stands in for the parts that do not exist on this system yet. It says so and does nothing.

use loosetype_contracts::*;

pub struct Missing;

impl HotkeySource for Missing {
    fn listen(&mut self, _events: Sender<HotkeyEvent>) -> Result<()> {
        Ok(())
    }

    fn bind(&mut self, bindings: &[Binding]) -> Result<Vec<BindOutcome>> {
        let refuse = |binding: &Binding| BindOutcome {
            id: binding.id,
            error: Some(ErrorCode::ShortcutUnsupported),
        };
        Ok(bindings.iter().map(refuse).collect())
    }

    fn poll_down(&self, _id: BindingId) -> Option<bool> {
        None
    }
}

impl TargetProbe for Missing {
    fn snapshot(&self) -> Target {
        Target::default()
    }

    fn is_same(&self, _target: &Target) -> SameTarget {
        SameTarget::Unknown
    }
}

impl TextDelivery for Missing {
    fn deliver(&self, _text: &Private<String>, _to: &Target, _mode: DeliverMode) -> Delivery {
        Delivery::Failed {
            code: ErrorCode::ClipboardUnavailable,
        }
    }
}

impl Permissions for Missing {
    fn check(&self, _capability: Capability, _app: Option<&Private<String>>) -> Grant {
        Grant::Unknown
    }

    fn request(&self, _capability: Capability) -> Result<()> {
        Err(ErrorCode::NotFound.into())
    }

    fn open_settings(&self, _capability: Capability) -> Result<()> {
        Err(ErrorCode::NotFound.into())
    }
}
