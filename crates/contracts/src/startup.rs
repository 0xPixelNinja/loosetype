use crate::Result;

/// Starting with the system. The user can also switch this off in the system, and that wins.
///
/// The app calls `set(true)` only when setup is finished or when the user turns the setting on. At
/// every start after setup, and when Settings opens, it copies `is_set` into
/// `Settings::start_at_login`, and never switches it on again by itself.
pub trait StartAtLogin: Send + Sync {
    /// Does not override the system: `is_set` can still be false after `set(true)`.
    fn set(&self, on: bool) -> Result<()>;
    /// Whether the app will really start, the system's own switch included.
    fn is_set(&self) -> Result<bool>;
}
