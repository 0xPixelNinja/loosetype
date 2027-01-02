use crate::Result;

/// Starting with the system. The user can also switch this off in the system, and that wins.
///
/// The app calls `set(true)` only when setup is finished or when the user turns the setting on, and
/// never switches it on again by itself. It keeps what the user asked for, but after setup the
/// screens see `is_set` in `Settings::start_at_login`. `AppService::login_blocked` tells them when
/// the two differ.
pub trait StartAtLogin: Send + Sync {
    /// Does not override the system: `is_set` can still be false after `set(true)`.
    fn set(&self, on: bool) -> Result<()>;
    /// Whether the app will really start, the system's own switch included.
    fn is_set(&self) -> Result<bool>;
}
