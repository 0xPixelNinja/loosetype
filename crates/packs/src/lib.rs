//! Language packs: list, download, verify, install.

mod choose;
mod disk;
mod fetch;
mod import;
mod install;
mod manager;
mod shelf;

pub use manager::{Options, Packs};
