//! What the server keeps: one SQLite file, and a small type for each kind of
//! thing in it. Every function here is one transaction, or joins the one it
//! is called in ([`Database::tx`]).

pub mod access;
pub mod accounts;
pub mod database;
pub mod group_settings;
pub mod mailbox;
mod migrations;
pub mod passwords;
pub mod phones;
pub mod tokens;

use std::sync::Arc;

pub use access::{Access, Invite, Session};
pub use accounts::{Account, Accounts};
pub use database::{Database, Tx};
pub use group_settings::GroupSettings;
pub use mailbox::{Mailbox, SentItem};
pub use passwords::{Passwords, StoredPassword};
pub use phones::{Phone, Phones};

/// The time, as Unix milliseconds. Tests bring their own, to skip ahead.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

pub const MINUTE: i64 = 60 * 1000;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;
