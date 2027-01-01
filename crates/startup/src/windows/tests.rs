//! Against the real registry, under a key of the test's own. The system's start-up list
//! is never touched.

use windows_registry::Type;

use super::*;

struct Sandbox {
    root: String,
    startup: SystemStartup,
}

impl Sandbox {
    fn new(test: &str) -> Self {
        let root = format!(r"Software\LoosetypeTest-{test}-{}", std::process::id());
        let startup = SystemStartup {
            run: format!(r"{root}\Run"),
            approved: format!(r"{root}\Approved"),
            program: std::env::current_exe().ok(),
        };
        Self { root, startup }
    }

    fn switch_in_system(&self, state: u8) {
        let data = [state, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        CURRENT_USER
            .create(&self.startup.approved)
            .and_then(|key| key.set_bytes(NAME, Type::Bytes, &data))
            .expect("write the switch");
    }

    fn stored(&self) -> Option<String> {
        read(&self.startup.run, |key| key.get_string(NAME)).expect("read")
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = CURRENT_USER.remove_tree(&self.root);
    }
}

#[test]
fn on_and_off_again() {
    let sandbox = Sandbox::new("on-off");
    let startup = &sandbox.startup;
    assert_eq!(startup.is_set(), Ok(false));
    assert_eq!(startup.set(false), Ok(()));
    assert_eq!(startup.set(true), Ok(()));
    assert_eq!(startup.is_set(), Ok(true));
    assert_eq!(startup.set(false), Ok(()));
    assert_eq!(startup.is_set(), Ok(false));
    assert_eq!(sandbox.stored(), None);
}

#[test]
fn the_system_switch_wins_and_is_never_undone() {
    let sandbox = Sandbox::new("switch");
    let startup = &sandbox.startup;
    assert_eq!(startup.set(true), Ok(()));
    sandbox.switch_in_system(3);
    assert_eq!(startup.is_set(), Ok(false));
    assert_eq!(startup.set(false), Ok(()));
    assert_eq!(startup.set(true), Ok(()));
    assert_eq!(startup.is_set(), Ok(false));
    sandbox.switch_in_system(2);
    assert_eq!(startup.is_set(), Ok(true));
}

#[test]
fn an_entry_for_a_program_that_is_gone_is_written_again() {
    let sandbox = Sandbox::new("moved");
    CURRENT_USER
        .create(&sandbox.startup.run)
        .and_then(|key| key.set_string(NAME, r#""C:\gone\loosetype.exe" --hidden"#))
        .expect("write the old entry");
    assert_eq!(sandbox.startup.is_set(), Ok(true));
    assert_eq!(sandbox.stored(), sandbox.startup.command().ok());
}
