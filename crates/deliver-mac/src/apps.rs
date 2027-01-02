//! What kind of app a bundle ID names.

use loosetype_contracts::AppKind;

const TERMINALS: [&str; 9] = [
    "com.apple.terminal",
    "com.googlecode.iterm2",
    "com.mitchellh.ghostty",
    "net.kovidgoyal.kitty",
    "org.alacritty",
    "com.github.wez.wezterm",
    "dev.warp.warp-stable",
    "co.zeit.hyper",
    "org.tabby",
];

const REMOTE_DESKTOPS: [&str; 11] = [
    "com.microsoft.rdc.macos",
    "com.apple.screensharing",
    "com.apple.remotedesktop",
    "com.teamviewer.teamviewer",
    "com.philandro.anydesk",
    "com.carriez.rustdesk",
    "com.parsecgaming.parsec",
    "com.vmware.horizon",
    "com.citrix.receiver.icaviewer.mac",
    "com.realvnc.vncviewer",
    "com.moonlight-stream.moonlight",
];

const PASSWORD_MANAGERS: [&str; 11] = [
    "com.apple.passwords",
    "com.apple.keychainaccess",
    "com.1password.1password",
    "com.agilebits.onepassword7",
    "com.bitwarden.desktop",
    "org.keepassxc.keepassxc",
    "com.dashlane.dashlanephonefinal",
    "com.lastpass.lastpass",
    "me.proton.pass.electron",
    "in.sinew.enpass-desktop",
    "com.nordpass.macos",
];

pub(crate) fn kind(bundle_id: &str) -> AppKind {
    let id = bundle_id.to_ascii_lowercase();
    let is_in = |list: &[&str]| list.contains(&id.as_str());
    if is_in(&TERMINALS) {
        AppKind::Terminal
    } else if is_in(&REMOTE_DESKTOPS) {
        AppKind::RemoteDesktop
    } else if is_in(&PASSWORD_MANAGERS) {
        AppKind::PasswordManager
    } else {
        AppKind::Normal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_are_recognised_whatever_the_case_of_the_id() {
        assert_eq!(kind("com.apple.Terminal"), AppKind::Terminal);
        assert_eq!(kind("com.apple.ScreenSharing"), AppKind::RemoteDesktop);
        assert_eq!(kind("com.apple.Passwords"), AppKind::PasswordManager);
        assert_eq!(kind("com.apple.TextEdit"), AppKind::Normal);
    }
}
