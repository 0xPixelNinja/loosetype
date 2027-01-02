//! What Windows keeps about a start-up program, apart from the registry itself.

use std::path::Path;

use crate::HIDDEN_ARGUMENT;

/// The command stored under the `Run` key. The path is quoted because it may contain spaces.
pub fn command(program: &Path) -> String {
    format!("\"{}\" {HIDDEN_ARGUMENT}", program.display())
}

/// The program of a command written by `command`.
pub fn program(command: &str) -> Option<&Path> {
    let (program, _) = command.strip_prefix('"')?.split_once('"')?;
    Some(Path::new(program))
}

/// Reads a `StartupApproved` value, which Task Manager and the Startup apps page write. Windows
/// does not document it: an odd first byte means off, and no value means on.
pub fn allowed(approved: Option<&[u8]>) -> bool {
    approved
        .and_then(<[u8]>::first)
        .is_none_or(|state| state & 1 == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_with_spaces_survives_the_command() {
        let path = Path::new(r"C:\Users\A B\Loosetype\loosetype.exe");
        let command = command(path);
        assert!(command.ends_with(" --hidden"));
        assert_eq!(program(&command), Some(path));
        assert_eq!(program(r"C:\other.exe -x"), None);
    }

    #[test]
    fn the_system_switch_is_the_lowest_bit_of_the_first_byte() {
        assert!(allowed(None));
        assert!(allowed(Some(&[])));
        assert!(allowed(Some(&[2, 0, 0, 0])));
        assert!(allowed(Some(&[6, 0, 0, 0])));
        assert!(!allowed(Some(&[3, 0, 0, 0])));
        assert!(!allowed(Some(&[7, 0, 0, 0])));
    }
}
