//! The menus as Tauri makes them, for the Mac.

use std::sync::Mutex;

use loosetype_contracts::{Error, ErrorCode, Result};
use tauri::menu::{CheckMenuItem, Menu as Native, MenuId, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Wry};

use crate::app::menu::{Action, Entry, Menu};

/// An item only carries a text, so the actions wait here. Both menus are made again and again,
/// and each time with new numbers.
pub struct Menus {
    handle: AppHandle,
    actions: Mutex<Actions>,
}

#[derive(Default)]
struct Actions {
    last: usize,
    known: Vec<(String, Action)>,
}

/// Enough for a few menus, of which only the last two can still be open.
const KEPT: usize = 1_000;

impl Menus {
    pub fn new(handle: AppHandle) -> Self {
        Self {
            handle,
            actions: Mutex::default(),
        }
    }

    pub fn action(&self, id: &MenuId) -> Option<Action> {
        let actions = self.actions.lock().ok()?;
        let found = actions.known.iter().find(|(known, _)| *known == id.0);
        found.map(|(_, action)| action.clone())
    }

    pub fn build(&self, menu: &Menu) -> Result<Native<Wry>> {
        let native = Native::new(&self.handle).map_err(failed)?;
        for entry in menu {
            match entry {
                Entry::Item {
                    label,
                    checked,
                    action,
                } => native.append(&self.item(label, *checked, action)?),
                Entry::Group { label, entries } => native.append(&self.group(label, entries)?),
                Entry::Separator => native.append(&self.separator()?),
            }
            .map_err(failed)?;
        }
        Ok(native)
    }

    fn group(&self, label: &str, entries: &[Entry]) -> Result<Submenu<Wry>> {
        let group = Submenu::new(&self.handle, label, true).map_err(failed)?;
        for entry in entries {
            match entry {
                Entry::Item {
                    label,
                    checked,
                    action,
                } => group.append(&self.item(label, *checked, action)?),
                Entry::Group { label, entries } => group.append(&self.group(label, entries)?),
                Entry::Separator => group.append(&self.separator()?),
            }
            .map_err(failed)?;
        }
        Ok(group)
    }

    fn separator(&self) -> Result<PredefinedMenuItem<Wry>> {
        PredefinedMenuItem::separator(&self.handle).map_err(failed)
    }

    fn item(&self, label: &str, checked: bool, action: &Action) -> Result<CheckMenuItem<Wry>> {
        let mut actions = self.actions.lock().map_err(|_| ErrorCode::Internal)?;
        actions.last += 1;
        let id = actions.last.to_string();
        if actions.known.len() >= KEPT {
            actions.known.drain(..KEPT / 2);
        }
        actions.known.push((id.clone(), action.clone()));
        drop(actions);
        CheckMenuItem::with_id(&self.handle, id, label, true, checked, None::<&str>).map_err(failed)
    }
}

fn failed(error: tauri::Error) -> Error {
    Error::with_detail(ErrorCode::Internal, error)
}
