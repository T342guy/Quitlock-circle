//! What the group's admins set on the Server page.

use std::sync::Arc;

use quitlock_core::circle::names;

use super::Database;
use crate::problem::{Problem, Result};

pub struct GroupSettings {
    db: Arc<Database>,
}

impl GroupSettings {
    pub fn new(db: Arc<Database>) -> GroupSettings {
        GroupSettings { db }
    }

    pub fn name(&self) -> Result<String> {
        Ok(self
            .read("name")?
            .unwrap_or_else(|| "QuitLock Circle".into()))
    }

    pub fn set_name(&self, name: &str) -> Result<()> {
        let name = names::title(name).ok_or_else(|| {
            Problem::Plain(format!(
                "A group name is up to {} letters, digits and ordinary signs.",
                names::MAX_TITLE
            ))
        })?;
        self.write("name", &name)
    }

    /// Whether new phones may ask to join.
    pub fn is_open(&self) -> Result<bool> {
        Ok(self.read("open")?.as_deref() != Some("no"))
    }

    pub fn set_open(&self, open: bool) -> Result<()> {
        self.write("open", if open { "yes" } else { "no" })
    }

    fn read(&self, name: &str) -> Result<Option<String>> {
        self.db.tx(|tx| {
            tx.one("SELECT value FROM setting WHERE name = ?", [name], |row| {
                Ok(row.get("value")?)
            })
        })
    }

    fn write(&self, name: &str, value: &str) -> Result<()> {
        self.db.tx(|tx| {
            tx.run(
                "INSERT INTO setting (name, value) VALUES (?, ?) ON CONFLICT (name) DO UPDATE SET value = excluded.value",
                [name, value],
            )?;
            Ok(())
        })
    }
}
