//! Keys sent to the window in front.

use windows::Win32::UI::Input::KeyboardAndMouse::*;

use crate::apps::Chord;
use crate::text::Stroke;

pub fn modifiers_down() -> bool {
    [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
        .iter()
        // SAFETY: reads the state of one key.
        .any(|key| unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0)
}

fn input(key: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: scan,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

/// A key with its place on the keyboard: a remote desktop and some programs read only that.
fn virtual_key(key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    // SAFETY: only looks the key up in the keyboard layout.
    let scan = unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC) };
    input(key, scan as u16, flags)
}

/// False when Windows did not take every key, for example while input is blocked.
fn send(inputs: &[INPUT]) -> bool {
    // SAFETY: the size is that of the elements passed.
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    sent as usize == inputs.len()
}

/// The key pressed and released while the modifiers are down.
fn held(modifiers: &[VIRTUAL_KEY], key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> Vec<INPUT> {
    let down = modifiers
        .iter()
        .map(|m| virtual_key(*m, KEYBD_EVENT_FLAGS(0)));
    let tap = [flags, flags | KEYEVENTF_KEYUP].map(|flags| virtual_key(key, flags));
    let up = modifiers
        .iter()
        .rev()
        .map(|m| virtual_key(*m, KEYEVENTF_KEYUP));
    down.chain(tap).chain(up).collect()
}

pub fn paste(chord: Chord) -> bool {
    send(&match chord {
        Chord::CtrlV => held(&[VK_CONTROL], VK_V, KEYBD_EVENT_FLAGS(0)),
        Chord::CtrlShiftV => held(&[VK_CONTROL, VK_SHIFT], VK_V, KEYBD_EVENT_FLAGS(0)),
        Chord::ShiftInsert => held(&[VK_SHIFT], VK_INSERT, KEYEVENTF_EXTENDEDKEY),
    })
}

pub fn enter() -> bool {
    send(&held(&[], VK_RETURN, KEYBD_EVENT_FLAGS(0)))
}

/// A line break is Shift+Enter, which starts a line without sending a message in chat apps.
pub fn type_strokes(strokes: &[Stroke]) -> bool {
    let mut inputs = Vec::new();
    for stroke in strokes {
        match *stroke {
            Stroke::LineBreak => {
                inputs.extend(held(&[VK_SHIFT], VK_RETURN, KEYBD_EVENT_FLAGS(0)));
            }
            Stroke::Unit(unit) => {
                let none = VIRTUAL_KEY(0);
                inputs.push(input(none, unit, KEYEVENTF_UNICODE));
                inputs.push(input(none, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
            }
        }
    }
    send(&inputs)
}
