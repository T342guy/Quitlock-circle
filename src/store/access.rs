//! Ways in: signed-in browsers, and links that let someone set a password.

use std::sync::Arc;

use quitlock_core::circle::Role;
use rusqlite::params;
use tracing::info;

use super::{Clock, DAY, Database, HOUR, MINUTE, accounts, tokens};
use crate::problem::Result;

const IDLE: i64 = 3 * DAY;
pub const LONGEST: i64 = 30 * DAY;
pub const INVITE: i64 = 7 * DAY;
pub const ADMIN_LINK: i64 = HOUR;

/// How long after typing the password a leader can sign without typing it again.
pub const CONFIRMED: i64 = 15 * MINUTE;

/// The same for making a key, which means writing 24 words down first.
pub const KEY_SETUP: i64 = HOUR;

/// A signed-in browser.
pub struct Session {
    pub account: String,
    /// When its person last typed their password.
    pub confirmed: i64,
}

/// A link for a new leader or admin, or with an account for someone who is
/// locked out.
pub struct Invite {
    pub role: Role,
    pub account: Option<String>,
}

pub struct Access {
    pub(super) db: Arc<Database>,
    pub(super) now: Clock,
}

impl Access {
    pub fn new(db: Arc<Database>, now: Clock) -> Access {
        Access { db, now }
    }

    /// Signs a browser in. Returns the cookie's value.
    pub fn start(&self, account: &str) -> Result<String> {
        let now = (self.now)();
        self.db.tx(|tx| {
            tx.run(
                "DELETE FROM session WHERE used < ? OR created < ?",
                [now - IDLE, now - LONGEST],
            )?;
            let token = tokens::token();
            tx.run(
                "INSERT INTO session (token_hash, account, created, used, confirmed) VALUES (?, ?, ?, ?, ?)",
                params![tokens::hash(&token), account, now, now, now],
            )?;
            Ok(token)
        })
    }

    pub fn session(&self, token: &str) -> Result<Option<Session>> {
        let now = (self.now)();
        let hash = tokens::hash(token);
        self.db.tx(|tx| {
            let found = tx.one(
                "SELECT account, confirmed, used FROM session WHERE token_hash = ? AND used >= ? AND created >= ?",
                params![hash, now - IDLE, now - LONGEST],
                |row| {
                    let session = Session {
                        account: row.get("account")?,
                        confirmed: row.get("confirmed")?,
                    };
                    Ok((session, row.get::<_, i64>("used")?))
                },
            )?;
            let Some((session, used)) = found else {
                return Ok(None);
            };
            // Not on every request: a page a minute is close enough.
            if now - used > MINUTE {
                tx.run(
                    "UPDATE session SET used = ? WHERE token_hash = ?",
                    params![now, hash],
                )?;
            }
            Ok(Some(session))
        })
    }

    /// The person typed their password again.
    pub fn confirm(&self, token: &str) -> Result<()> {
        self.db.tx(|tx| {
            tx.run(
                "UPDATE session SET confirmed = ? WHERE token_hash = ?",
                params![(self.now)(), tokens::hash(token)],
            )?;
            Ok(())
        })
    }

    pub fn end(&self, token: &str) -> Result<()> {
        self.db.tx(|tx| {
            tx.run(
                "DELETE FROM session WHERE token_hash = ?",
                [tokens::hash(token)],
            )?;
            Ok(())
        })
    }

    /// The secret part of a link that makes a new account with `role`, or
    /// sets the password of `account` anew.
    pub fn invite(&self, role: Role, account: Option<&str>, lifetime: i64) -> Result<String> {
        let now = (self.now)();
        self.db.tx(|tx| {
            tx.run("DELETE FROM invite WHERE expires < ?", [now])?;
            let token = tokens::token();
            tx.run(
                "INSERT INTO invite (token_hash, role, account, created, expires) VALUES (?, ?, ?, ?, ?)",
                params![tokens::hash(&token), role.as_str(), account, now, now + lifetime],
            )?;
            info!(role = role.as_str(), for_account = account, "link made");
            Ok(token)
        })
    }

    pub fn invited(&self, token: &str) -> Result<Option<Invite>> {
        self.db.tx(|tx| {
            tx.one(
                "SELECT role, account FROM invite WHERE token_hash = ? AND expires > ?",
                params![tokens::hash(token), (self.now)()],
                |row| {
                    Ok(Invite {
                        role: accounts::role_in(row)?,
                        account: row.get("account")?,
                    })
                },
            )
        })
    }

    /// Uses the link up. False if someone else just did.
    pub fn use_invite(&self, token: &str) -> Result<bool> {
        self.db.tx(|tx| {
            let used = tx.run(
                "DELETE FROM invite WHERE token_hash = ?",
                [tokens::hash(token)],
            )?;
            Ok(used == 1)
        })
    }
}
