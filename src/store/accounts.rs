//! The people of the group: nicknames, titles, roles, passwords and leaders'
//! public keys.

use std::sync::Arc;

use quitlock_core::circle::{Leader, Role, names};
use rusqlite::{Row, params};
use tracing::info;

use super::{Clock, Database, StoredPassword, tokens};
use crate::problem::{Problem, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub id: String,
    pub role: Role,
    pub nickname: String,
    pub title: String,
    /// A leader's key, made in their browser. The server never has the
    /// private half.
    pub public_key: Option<[u8; 32]>,
}

impl Account {
    pub fn full_name(&self) -> String {
        names::full(&self.nickname, &self.title, self.role)
    }

    pub fn title_and_role(&self) -> String {
        names::title_and_role(&self.title, self.role)
    }

    pub fn to_leader(&self) -> Leader {
        Leader {
            id: self.id.clone(),
            nickname: self.nickname.clone(),
            title: self.title.clone(),
            role: self.role,
            public_key: self.public_key,
        }
    }
}

pub struct Accounts {
    db: Arc<Database>,
    now: Clock,
}

impl Accounts {
    pub fn new(db: Arc<Database>, now: Clock) -> Accounts {
        Accounts { db, now }
    }

    pub fn find(&self, id: &str) -> Result<Option<Account>> {
        self.db
            .tx(|tx| tx.one("SELECT * FROM account WHERE id = ?", [id], account))
    }

    pub fn named(&self, nickname: &str) -> Result<Option<Account>> {
        self.db.tx(|tx| {
            tx.one(
                "SELECT * FROM account WHERE nickname_key = ?",
                [names::key(nickname)],
                account,
            )
        })
    }

    /// Admins first, then by name.
    pub fn leaders(&self) -> Result<Vec<Account>> {
        self.db.tx(|tx| {
            tx.all(
                "SELECT * FROM account WHERE role IN ('admin', 'leader') ORDER BY role, nickname_key",
                [],
                account,
            )
        })
    }

    pub fn has_admin(&self) -> Result<bool> {
        self.has_admin_besides("")
    }

    fn has_admin_besides(&self, id: &str) -> Result<bool> {
        self.db.tx(|tx| {
            let admins = tx.count(
                "SELECT COUNT(*) FROM account WHERE role = 'admin' AND password_hash IS NOT NULL AND id <> ?",
                [id],
            )?;
            Ok(admins > 0)
        })
    }

    pub fn create(
        &self,
        role: Role,
        nickname: &str,
        password: Option<&StoredPassword>,
    ) -> Result<Account> {
        let name = tidy_nickname(nickname)?;
        self.db.tx(|tx| {
            self.require_free(&name, "")?;
            let id = tokens::id();
            tx.run(
                "INSERT INTO account (id, role, nickname, nickname_key, title, created) VALUES (?, ?, ?, ?, ?, ?)",
                params![id, role.as_str(), name, names::key(&name), role.label(), (self.now)()],
            )?;
            if let Some(password) = password {
                self.set_password(&id, password)?;
            }
            info!(account = id, role = role.as_str(), "account made");
            self.find(&id)?
                .ok_or_else(|| Problem::failed("a new account is not there"))
        })
    }

    pub fn rename(&self, id: &str, nickname: &str) -> Result<()> {
        let name = tidy_nickname(nickname)?;
        self.db.tx(|tx| {
            self.require_free(&name, id)?;
            tx.run(
                "UPDATE account SET nickname = ?, nickname_key = ? WHERE id = ?",
                params![name, names::key(&name), id],
            )?;
            tx.run("UPDATE phone SET alias = ? WHERE account = ?", [&name, id])?;
            info!(account = id, "account renamed");
            Ok(())
        })
    }

    pub fn set_title(&self, id: &str, title: &str) -> Result<()> {
        let title = names::title(title).ok_or_else(|| {
            Problem::Plain(format!(
                "A title is up to {} letters, digits and ordinary signs.",
                names::MAX_TITLE
            ))
        })?;
        self.db.tx(|tx| {
            tx.run("UPDATE account SET title = ? WHERE id = ?", [&title, id])?;
            info!(account = id, "title changed");
            Ok(())
        })
    }

    /// Makes a leader an admin, or an admin a leader. Members stay members:
    /// their account is their phone's.
    pub fn set_role(&self, id: &str, role: Role) -> Result<()> {
        self.db.tx(|tx| {
            let account = self
                .find(id)?
                .ok_or_else(|| Problem::plain("That person is no longer here."))?;
            if !account.role.leads() || !role.leads() {
                return Err(Problem::plain(
                    "A member's account belongs to their phone. Invite them as a leader instead.",
                ));
            }
            if account.role == role {
                return Ok(());
            }
            self.require_another_admin(&account)?;
            // A title that only said the old role says the new one; one that
            // was chosen stays.
            let said_role = names::key(&account.title) == names::key(account.role.label());
            let title = if said_role {
                role.label()
            } else {
                &account.title
            };
            tx.run(
                "UPDATE account SET role = ?, title = ? WHERE id = ?",
                [role.as_str(), title, id],
            )?;
            info!(account = id, role = role.as_str(), "role changed");
            Ok(())
        })
    }

    pub fn password(&self, id: &str) -> Result<Option<StoredPassword>> {
        self.db.tx(|tx| {
            tx.one(
                "SELECT * FROM account WHERE id = ? AND password_hash IS NOT NULL",
                [id],
                |row| {
                    Ok(StoredPassword {
                        salt: row.get("password_salt")?,
                        hash: row.get("password_hash")?,
                        memory_kib: row.get("password_memory")?,
                        passes: row.get("password_passes")?,
                    })
                },
            )
        })
    }

    /// A new password signs every browser out.
    pub fn set_password(&self, id: &str, password: &StoredPassword) -> Result<()> {
        self.db.tx(|tx| {
            tx.run(
                "UPDATE account SET password_salt = ?, password_hash = ?, password_memory = ?, password_passes = ? WHERE id = ?",
                params![password.salt, password.hash, password.memory_kib, password.passes, id],
            )?;
            tx.run("DELETE FROM session WHERE account = ?", [id])?;
            info!(account = id, "password set");
            Ok(())
        })
    }

    pub fn set_key(&self, id: &str, key: &[u8; 32]) -> Result<()> {
        self.db.tx(|tx| {
            let others = tx.count(
                "SELECT COUNT(*) FROM account WHERE public_key = ? AND id <> ?",
                params![key, id],
            )?;
            if others > 0 {
                return Err(Problem::plain(
                    "Someone else in this group already uses that key.",
                ));
            }
            let replaced = self.find(id)?.is_some_and(|a| a.public_key.is_some());
            tx.run(
                "UPDATE account SET public_key = ? WHERE id = ?",
                params![key, id],
            )?;
            info!(account = id, replaced, "leader's key set");
            Ok(())
        })
    }

    /// Removes a leader. Phones keep them as a partner until each member
    /// removes them there.
    pub fn remove_leader(&self, id: &str) -> Result<()> {
        self.db.tx(|tx| {
            let Some(account) = self.find(id)? else {
                return Ok(());
            };
            if !account.role.leads() {
                return Err(Problem::plain("Remove a member from their phone's page."));
            }
            self.require_another_admin(&account)?;
            tx.run("DELETE FROM account WHERE id = ?", [id])?;
            info!(account = id, "leader removed");
            Ok(())
        })
    }

    /// Whether `nickname` is free, among people and among phones waiting to
    /// join. `except` and `except_phone` may hold it; "" is nobody.
    pub fn is_free(&self, nickname: &str, except: &str, except_phone: &str) -> Result<bool> {
        let key = names::key(nickname);
        self.db.tx(|tx| {
            let people = tx.count(
                "SELECT COUNT(*) FROM account WHERE nickname_key = ? AND id <> ?",
                [&key, except],
            )?;
            let asking = tx.all(
                "SELECT alias FROM phone WHERE joined IS NULL AND id <> ?",
                [except_phone],
                |row| Ok(row.get::<_, String>("alias")?),
            )?;
            Ok(people == 0 && asking.iter().all(|alias| names::key(alias) != key))
        })
    }

    fn require_free(&self, nickname: &str, except: &str) -> Result<()> {
        match self.is_free(nickname, except, "")? {
            true => Ok(()),
            false => Err(Problem::plain(
                "Someone in this group already goes by that name.",
            )),
        }
    }

    /// Refuses to take the last admin away.
    fn require_another_admin(&self, account: &Account) -> Result<()> {
        if account.role != Role::Admin || self.has_admin_besides(&account.id)? {
            return Ok(());
        }
        Err(Problem::plain(
            "The group needs at least one admin. Make someone else an admin first.",
        ))
    }
}

fn tidy_nickname(text: &str) -> Result<String> {
    names::nickname(text).ok_or_else(|| {
        Problem::Plain(format!(
            "A nickname is up to {} letters, digits and ordinary signs.",
            names::MAX_NICKNAME
        ))
    })
}

fn account(row: &Row) -> Result<Account> {
    Ok(Account {
        id: row.get("id")?,
        role: role_in(row)?,
        nickname: row.get("nickname")?,
        title: row.get("title")?,
        public_key: row.get("public_key")?,
    })
}

pub(super) fn role_in(row: &Row) -> Result<Role> {
    Role::parse(&row.get::<_, String>("role")?)
        .ok_or_else(|| Problem::failed("a role is not one this version knows"))
}
