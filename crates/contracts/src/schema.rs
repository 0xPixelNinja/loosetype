//! Database schema, version 1. A change is a new file and a new migration, never an edit.

pub const V1: &str = include_str!("../schemas/database.v1.sql");
/// Stored in `PRAGMA user_version`.
pub const VERSION: u32 = 1;
