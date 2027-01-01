//! Whether the laptop's lid is closed. A Mac tells through its I/O registry,
//! Windows through a power notification.

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use self::windows::{closed, watch};

/// Windows reports changes, so it has to be asked early. Other systems are read
/// when needed.
#[cfg(not(windows))]
pub fn watch() {}

#[cfg(target_os = "macos")]
pub fn closed() -> bool {
    std::process::Command::new("/usr/sbin/ioreg")
        .args(["-r", "-k", "AppleClamshellState", "-d", "1"])
        .output()
        .is_ok_and(|output| says_closed(&String::from_utf8_lossy(&output.stdout)))
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn closed() -> bool {
    false
}

#[cfg(any(target_os = "macos", test))]
fn says_closed(registry: &str) -> bool {
    registry.contains("\"AppleClamshellState\" = Yes")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_lid_state_from_the_registry_listing() {
        assert!(says_closed("  |   \"AppleClamshellState\" = Yes\n"));
        assert!(!says_closed("  |   \"AppleClamshellState\" = No\n"));
        // A desktop Mac has no lid.
        assert!(!says_closed(""));
    }
}
