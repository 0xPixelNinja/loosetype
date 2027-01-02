//! The microphone switches of the privacy settings. Windows has a desktop API for them, but it
//! answers "allowed" for a desktop program even when they are off.

use loosetype_contracts::Grant;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::core::{PCWSTR, w};

const ALL_APPS: PCWSTR = w!(
    "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\microphone"
);
const DESKTOP_APPS: PCWSTR = w!(
    "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\microphone\\NonPackaged"
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Switch {
    On,
    Off,
    /// Never set, which Windows treats as on.
    Unset,
    Unreadable,
}

/// The device, the user and "let desktop apps use the microphone": one of them off is enough.
pub(crate) fn microphone(read: impl Fn(HKEY, PCWSTR) -> Switch) -> Grant {
    let switches = [
        read(HKEY_LOCAL_MACHINE, ALL_APPS),
        read(HKEY_CURRENT_USER, ALL_APPS),
        read(HKEY_CURRENT_USER, DESKTOP_APPS),
    ];
    if switches.contains(&Switch::Off) {
        Grant::Denied
    } else if switches.contains(&Switch::Unreadable) {
        Grant::Unknown
    } else {
        Grant::Granted
    }
}

pub(crate) fn read(hive: HKEY, key: PCWSTR) -> Switch {
    let mut text = [0_u16; 16];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: the names are constant, and `size` is the size of `text` in bytes.
    let status = unsafe {
        RegGetValueW(
            hive,
            key,
            w!("Value"),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Switch::Unset;
    }
    if status != ERROR_SUCCESS {
        return Switch::Unreadable;
    }
    let length = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    match String::from_utf16_lossy(&text[..length]).as_str() {
        "Allow" => Switch::On,
        "Deny" => Switch::Off,
        _ => Switch::Unreadable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The device, user and desktop switches, in the order they are read.
    fn grant(switches: [Switch; 3]) -> Grant {
        microphone(|hive, key| {
            // SAFETY: both names are constant strings.
            let desktop = unsafe { key.as_wide() == DESKTOP_APPS.as_wide() };
            match (hive == HKEY_LOCAL_MACHINE, desktop) {
                (true, _) => switches[0],
                (false, false) => switches[1],
                (false, true) => switches[2],
            }
        })
    }

    #[test]
    fn any_switch_that_is_off_denies() {
        use Switch::{Off, On, Unreadable};
        for switches in [[Off, On, On], [On, Off, On], [On, On, Off]] {
            assert_eq!(grant(switches), Grant::Denied, "{switches:?}");
        }
        assert_eq!(grant([Unreadable, Off, On]), Grant::Denied);
    }

    #[test]
    fn untouched_switches_allow() {
        use Switch::{On, Unset};
        assert_eq!(grant([Unset, Unset, Unset]), Grant::Granted);
        assert_eq!(grant([On, On, Unset]), Grant::Granted);
    }

    #[test]
    fn a_switch_that_cannot_be_read_is_unknown() {
        use Switch::{On, Unreadable};
        assert_eq!(grant([On, Unreadable, On]), Grant::Unknown);
    }
}
