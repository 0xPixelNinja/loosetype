//! What kind of program a window belongs to, from its file name and window class.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Normal,
    Terminal,
    RemoteDesktop,
    PasswordManager,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chord {
    CtrlV,
    CtrlShiftV,
    ShiftInsert,
}

const TERMINAL_CLASSES: [&str; 4] = [
    "consolewindowclass",
    "cascadia_hosting_window_class",
    "mintty",
    "putty",
];

const TERMINALS: [&str; 16] = [
    "windowsterminal",
    "cmd",
    "powershell",
    "pwsh",
    "conhost",
    "openconsole",
    "mintty",
    "putty",
    "alacritty",
    "wezterm-gui",
    "kitty",
    "conemu",
    "conemu64",
    "tabby",
    "hyper",
    "mobaxterm",
];

const REMOTE_DESKTOPS: [&str; 14] = [
    "mstsc",
    "msrdc",
    "windows365",
    "vmconnect",
    "wfica32",
    "cdviewer",
    "vmware-view",
    "horizon_client",
    "anydesk",
    "teamviewer",
    "rustdesk",
    "parsecd",
    "vncviewer",
    "moonlight",
];

const PASSWORD_MANAGERS: [&str; 10] = [
    "1password",
    "bitwarden",
    "keepass",
    "keepassxc",
    "dashlane",
    "lastpass",
    "protonpass",
    "enpass",
    "nordpass",
    "credentialuibroker",
];

/// The file name without its folder and `.exe`.
pub fn stem(path: &str) -> &str {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    match name
        .len()
        .checked_sub(4)
        .and_then(|at| name.split_at_checked(at))
    {
        Some((stem, end)) if end.eq_ignore_ascii_case(".exe") => stem,
        _ => name,
    }
}

pub fn kind(program: &str, class: &str) -> Kind {
    let program = stem(program).to_ascii_lowercase();
    let is_in = |list: &[&str]| list.contains(&program.as_str());
    if is_in(&TERMINALS) || TERMINAL_CLASSES.contains(&class.to_ascii_lowercase().as_str()) {
        Kind::Terminal
    } else if is_in(&REMOTE_DESKTOPS) {
        Kind::RemoteDesktop
    } else if is_in(&PASSWORD_MANAGERS) {
        Kind::PasswordManager
    } else {
        Kind::Normal
    }
}

/// Terminals that paste on Ctrl+Shift+V unless the user has changed it.
const CTRL_SHIFT_V: [&str; 4] = ["alacritty", "wezterm-gui", "tabby", "hyper"];

/// mintty and PuTTY do not paste on Ctrl+V either.
pub fn paste_chord(program: &str, class: &str) -> Chord {
    let program = stem(program).to_ascii_lowercase();
    if class.eq_ignore_ascii_case("mintty") || class.eq_ignore_ascii_case("putty") {
        Chord::ShiftInsert
    } else if CTRL_SHIFT_V.contains(&program.as_str()) {
        Chord::CtrlShiftV
    } else {
        Chord::CtrlV
    }
}

/// Firefox starts to follow the focus only once something has asked it for it, and until then
/// calls a password field the page. `class` is that of a Firefox window.
pub fn follows_focus_only_when_asked(class: &str) -> bool {
    class == "MozillaWindowClass"
}

/// Chrome, Edge and programs built on them, such as code editors and chat apps.
pub fn is_chromium(class: &str) -> bool {
    class == "Chrome_WidgetWin_1"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_recognised_by_name_or_window_class() {
        let cmd = r"C:\Windows\System32\CMD.EXE";
        assert_eq!(kind(cmd, ""), Kind::Terminal);
        assert_eq!(kind("python.exe", "ConsoleWindowClass"), Kind::Terminal);
        assert_eq!(
            kind("mstsc.exe", "TscShellContainerClass"),
            Kind::RemoteDesktop
        );
        assert_eq!(kind("KeePassXC.exe", ""), Kind::PasswordManager);
        assert_eq!(kind("notepad.exe", "Notepad"), Kind::Normal);
        assert_eq!(kind("é", ""), Kind::Normal);
    }

    #[test]
    fn terminals_without_ctrl_v_get_shift_insert() {
        assert_eq!(paste_chord("putty.exe", "PuTTY"), Chord::ShiftInsert);
        assert_eq!(paste_chord("cmd.exe", "ConsoleWindowClass"), Chord::CtrlV);
    }

    #[test]
    fn terminals_that_paste_with_shift_get_it() {
        for program in ["Alacritty.exe", "wezterm-gui.exe", "Tabby.exe", "Hyper.exe"] {
            assert_eq!(paste_chord(program, ""), Chord::CtrlShiftV, "{program}");
        }
        assert_eq!(paste_chord("WindowsTerminal.exe", ""), Chord::CtrlV);
    }

    #[test]
    fn chromium_programs_are_known_by_their_window_class() {
        assert!(is_chromium("Chrome_WidgetWin_1"));
        assert!(!is_chromium("Chrome_RenderWidgetHostHWND"));
    }

    #[test]
    fn only_firefox_has_to_be_asked_early() {
        assert!(follows_focus_only_when_asked("MozillaWindowClass"));
        assert!(!follows_focus_only_when_asked("Chrome_WidgetWin_1"));
    }
}
