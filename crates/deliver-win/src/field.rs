//! Whether the focused element takes text, from what accessibility says about it.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// An edit box or a document.
    Text,
    /// A button, a list item and the like.
    Inert,
    Other,
}

/// `writable` is `None` when the element has no value to set. `None` as a result means that it is
/// not certain either way.
pub fn editable(control: Control, writable: Option<bool>, has_text: bool) -> Option<bool> {
    match (control, writable) {
        (Control::Text | Control::Other, Some(true)) => Some(true),
        (Control::Inert, None | Some(false)) if !has_text => Some(false),
        _ => None,
    }
}

/// Style bits of the classic Windows text boxes.
const MULTILINE: i32 = 0x4;
const PASSWORD: i32 = 0x20;

/// Whether the window class and style are those of a classic password box.
pub fn has_password_style(class: &str, style: i32) -> bool {
    class.to_ascii_lowercase().contains("edit") && style & PASSWORD != 0
}

/// Whether a classic text box keeps line breaks. `None` for anything else, because the style bits
/// of other window classes mean other things.
pub fn keeps_line_breaks(class: &str, style: i32) -> Option<bool> {
    let class = class.to_ascii_lowercase();
    let classic = class == "edit" || class.starts_with("richedit") || class.contains(".edit.");
    classic.then_some(style & MULTILINE != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_certain_answers_are_given() {
        assert_eq!(editable(Control::Text, Some(true), true), Some(true));
        assert_eq!(editable(Control::Inert, None, false), Some(false));
        // Web editors often describe their text area wrongly.
        assert_eq!(editable(Control::Text, Some(false), true), None);
        assert_eq!(editable(Control::Text, None, true), None);
        assert_eq!(editable(Control::Inert, None, true), None);
        assert_eq!(editable(Control::Other, None, false), None);
    }

    #[test]
    fn a_classic_box_says_whether_it_has_one_line() {
        assert_eq!(keeps_line_breaks("Edit", 0), Some(false));
        assert_eq!(keeps_line_breaks("RichEditD2DPT", MULTILINE), Some(true));
        assert_eq!(
            keeps_line_breaks("WindowsForms10.EDIT.app.0", 0),
            Some(false)
        );
        assert_eq!(keeps_line_breaks("Chrome_WidgetWin_1", 0), None);
        assert!(has_password_style("Edit", PASSWORD));
        assert!(!has_password_style("Static", PASSWORD));
    }
}
