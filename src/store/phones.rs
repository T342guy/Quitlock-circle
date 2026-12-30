//! The phones: those asking to join, those that did, and what each last
//! reported.

use std::sync::Arc;

use quitlock_core::circle::{Device, Overview, Sync, fields};
use quitlock_core::cjson::Value;
use quitlock_core::config::Config;
use quitlock_core::eventlog::{self, Chain, Entry};
use quitlock_core::status::PhoneStatus;
use rusqlite::{Row, params};
use tracing::{info, warn};

use super::{Clock, DAY, Database, HOUR, Tx, mailbox, tokens};
use crate::problem::{Problem, Result};

/// An unanswered request to join is dropped after this long.
const ASK: i64 = 7 * DAY;
const CODE: i64 = HOUR;
const KEEP_LOGS: i64 = 5;

/// Longer than any entry QuitLock writes except a config with thousands of
/// entries.
const MAX_LINE: usize = 1024 * 1024;

/// Entries kept of one phone: as many as the phone itself keeps.
const MAX_ENTRIES: i64 = 5000;

/// Characters of history kept of one phone. 5000 ordinary entries take a
/// tenth of it.
pub const MAX_HISTORY: i64 = 16 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Phone {
    pub id: String,
    pub device_id: [u8; 16],
    pub link_key: [u8; 32],
    pub alias: String,
    /// The member's account, once the phone has joined.
    pub account: Option<String>,
    pub device: Device,
    pub asked: i64,
    /// None while a leader has yet to accept it.
    pub joined: Option<i64>,
    pub last_seq: i64,
    pub last_heard: i64,
    /// How far the phone's clock is ahead of the server's, in milliseconds.
    pub clock_ahead: i64,
    /// What it said of itself. None until its first sync as a member.
    pub report: Option<Report>,
    /// The envelope of the change waiting on the phone.
    pub waiting: Option<Vec<u8>>,
    /// The history entry where the chain first did not hold.
    pub chain_broken: Option<i64>,
}

/// An overview, with the parts of it that pages and rules look at read out.
#[derive(Debug, Clone)]
pub struct Report {
    pub overview: Overview,
    pub status: PhoneStatus,
    /// None as well when this version cannot read the config.
    pub config: Option<Config>,
}

impl Phone {
    pub fn status(&self) -> Option<&PhoneStatus> {
        self.report.as_ref().map(|report| &report.status)
    }

    pub fn config(&self) -> Option<&Config> {
        self.report.as_ref()?.config.as_ref()
    }

    /// Public keys that are partners on the phone, as it last reported.
    pub fn partner_keys(&self) -> &[[u8; 32]] {
        self.status().map_or(&[], |status| &status.partner_keys)
    }

    pub fn has_partner(&self, key: Option<&[u8; 32]>) -> bool {
        key.is_some_and(|key| self.partner_keys().contains(key))
    }

    pub fn is_armed(&self) -> bool {
        self.status().is_some_and(PhoneStatus::armed)
    }
}

/// An app log a member sent.
pub struct AppLog {
    pub id: String,
    pub received: i64,
    pub size: i64,
}

pub struct Phones {
    db: Arc<Database>,
    now: Clock,
}

impl Phones {
    pub fn new(db: Arc<Database>, now: Clock) -> Phones {
        Phones { db, now }
    }

    pub fn find(&self, id: &str) -> Result<Option<Phone>> {
        self.one("SELECT * FROM phone WHERE id = ?", [id])
    }

    pub fn with_link_key(&self, key: &[u8; 32]) -> Result<Option<Phone>> {
        self.one("SELECT * FROM phone WHERE link_key = ?", [key])
    }

    pub fn of_account(&self, account: &str) -> Result<Option<Phone>> {
        self.one("SELECT * FROM phone WHERE account = ?", [account])
    }

    /// The phone with this device ID, if it has joined.
    pub fn member(&self, device_id: &[u8; 16]) -> Result<Option<Phone>> {
        self.one(
            "SELECT * FROM phone WHERE device_id = ? AND joined IS NOT NULL",
            [device_id],
        )
    }

    fn one(&self, sql: &str, values: impl rusqlite::Params) -> Result<Option<Phone>> {
        self.db.tx(|tx| tx.one(sql, values, phone))
    }

    pub fn members(&self) -> Result<Vec<Phone>> {
        self.db.tx(|tx| {
            tx.all(
                "SELECT * FROM phone WHERE joined IS NOT NULL ORDER BY alias COLLATE NOCASE",
                [],
                phone,
            )
        })
    }

    /// Phones asking to join, oldest first.
    pub fn asking(&self) -> Result<Vec<Phone>> {
        self.db.tx(|tx| {
            tx.run(
                "DELETE FROM phone WHERE joined IS NULL AND asked < ?",
                [(self.now)() - ASK],
            )?;
            tx.all(
                "SELECT * FROM phone WHERE joined IS NULL ORDER BY asked",
                [],
                phone,
            )
        })
    }

    pub fn ask(
        &self,
        device_id: &[u8; 16],
        link_key: &[u8; 32],
        seq: i64,
        device: &Device,
        alias: &str,
    ) -> Result<()> {
        let now = (self.now)();
        self.db.tx(|tx| {
            // Asking again, for example under another name, replaces the first time.
            tx.run(
                "DELETE FROM phone WHERE joined IS NULL AND device_id = ?",
                [device_id],
            )?;
            let id = tokens::id();
            tx.run(
                "INSERT INTO phone (id, device_id, link_key, alias, device, asked, last_seq, last_heard) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                params![id, device_id, link_key, alias, encode(&device.to_value())?, now, seq, now],
            )?;
            info!(phone = id, "phone asks to join");
            Ok(())
        })
    }

    /// Lets `id` in as the phone of `account`.
    pub fn join(&self, id: &str, account: &str) -> Result<()> {
        self.db.tx(|tx| {
            tx.run(
                "UPDATE phone SET joined = ?, account = ? WHERE id = ?",
                params![(self.now)(), account, id],
            )?;
            info!(phone = id, account, "phone joined");
            Ok(())
        })
    }

    /// Notes that a message arrived, so that it cannot be used again.
    pub fn heard(&self, id: &str, seq: i64) -> Result<()> {
        self.db.tx(|tx| {
            tx.run(
                "UPDATE phone SET last_seq = ?, last_heard = ? WHERE id = ?",
                params![seq, (self.now)(), id],
            )?;
            Ok(())
        })
    }

    /// Keeps what a phone reported. Returns the first history entry still
    /// missing.
    pub fn report(&self, id: &str, sync: &Sync) -> Result<i64> {
        self.db.tx(|tx| {
            tx.run(
                "UPDATE phone SET overview = ?, device = ?, waiting = ?, clock_ahead = ? WHERE id = ?",
                params![
                    encode(&sync.overview.to_value())?,
                    encode(&sync.overview.device.to_value())?,
                    sync.waiting,
                    sync.now as i64 - (self.now)(),
                    id
                ],
            )?;
            // Signatures are over one payload: for any other they are worth nothing.
            let payload = sync.waiting.as_deref().and_then(mailbox::payload_of);
            let hash = payload.map_or(Vec::new(), |it| tokens::sha256(&it).to_vec());
            tx.run(
                "DELETE FROM approval WHERE phone = ? AND payload_hash <> ?",
                params![id, hash],
            )?;
            add_history(tx, id, &sync.history)?;
            history_from(tx, id)
        })
    }

    /// History entries before entry `before`, newest first.
    pub fn history(&self, id: &str, before: i64, count: i64) -> Result<Vec<Entry>> {
        let lines = self.db.tx(|tx| {
            tx.all(
                "SELECT line FROM history WHERE phone = ? AND i < ? ORDER BY i DESC LIMIT ?",
                params![id, before, count],
                |row| Ok(row.get::<_, String>("line")?),
            )
        })?;
        Ok(lines
            .iter()
            .filter_map(|line| eventlog::parse(line).ok())
            .collect())
    }

    /// Every line exactly as the phone stored it, for `quitlock log verify`.
    pub fn history_file(&self, id: &str) -> Result<String> {
        let lines = self.db.tx(|tx| {
            tx.all(
                "SELECT line FROM history WHERE phone = ? ORDER BY i",
                [id],
                |row| Ok(row.get::<_, String>("line")? + "\n"),
            )
        })?;
        Ok(lines.concat())
    }

    /// A new one-time code to set a password with, and when it stops
    /// working. The one before it stops at once.
    pub fn new_code(&self, id: &str) -> Result<(String, i64)> {
        let code = tokens::code();
        let expires = (self.now)() + CODE;
        self.db.tx(|tx| {
            tx.run(
                "UPDATE phone SET code_hash = ?, code_expires = ? WHERE id = ?",
                params![tokens::hash_code(&code), expires, id],
            )
        })?;
        Ok((code, expires))
    }

    /// Uses up `code` for the phone of `account`. False if it is not the
    /// one, or too old.
    pub fn use_code(&self, account: &str, code: &str) -> Result<bool> {
        self.db.tx(|tx| {
            let used = tx.run(
                "UPDATE phone SET code_hash = NULL, code_expires = NULL WHERE account = ? AND code_hash = ? AND code_expires > ?",
                params![account, tokens::hash_code(code), (self.now)()],
            )?;
            Ok(used == 1)
        })
    }

    pub fn add_log(&self, id: &str, lines: &[String]) -> Result<()> {
        self.db.tx(|tx| {
            tx.run(
                "INSERT INTO app_log (id, phone, received, text) VALUES (?, ?, ?, ?)",
                params![tokens::id(), id, (self.now)(), lines.join("\n")],
            )?;
            tx.run(
                "DELETE FROM app_log WHERE phone = ?1 AND id NOT IN (SELECT id FROM app_log WHERE phone = ?1 ORDER BY received DESC, id LIMIT ?2)",
                params![id, KEEP_LOGS],
            )?;
            info!(phone = id, lines = lines.len(), "app log received");
            Ok(())
        })
    }

    pub fn logs(&self, id: &str) -> Result<Vec<AppLog>> {
        self.db.tx(|tx| {
            tx.all(
                "SELECT id, received, length(text) AS size FROM app_log WHERE phone = ? ORDER BY received DESC",
                [id],
                |row| {
                    Ok(AppLog {
                        id: row.get("id")?,
                        received: row.get("received")?,
                        size: row.get("size")?,
                    })
                },
            )
        })
    }

    pub fn log(&self, id: &str, log: &str) -> Result<Option<String>> {
        self.db.tx(|tx| {
            tx.one(
                "SELECT text FROM app_log WHERE phone = ? AND id = ?",
                [id, log],
                |row| Ok(row.get("text")?),
            )
        })
    }

    /// Deletes everything held of a phone, its member's account included.
    pub fn remove(&self, id: &str) -> Result<()> {
        self.db.tx(|tx| {
            let account = self.find(id)?.and_then(|phone| phone.account);
            tx.run("DELETE FROM phone WHERE id = ?", [id])?;
            if let Some(account) = account {
                tx.run(
                    "DELETE FROM account WHERE id = ? AND role = 'member'",
                    [account],
                )?;
            }
            Ok(())
        })?;
        self.db.forget()?;
        info!(phone = id, "phone removed, with everything it sent");
        Ok(())
    }
}

/// The first history entry not here yet.
fn history_from(tx: &Tx, id: &str) -> Result<i64> {
    tx.count(
        "SELECT COALESCE(MAX(i) + 1, 0) FROM history WHERE phone = ?",
        [id],
    )
}

fn add_history(tx: &Tx, id: &str, lines: &[String]) -> Result<()> {
    let from = history_from(tx, id)?;
    let fresh: Vec<(i64, &String)> = lines
        .iter()
        .filter(|line| line.len() <= MAX_LINE)
        .filter_map(|line| {
            let entry = Value::parse(line.as_bytes()).ok()?;
            Some((fields::number(&entry, "i")? as i64, line))
        })
        .filter(|(index, _)| *index >= from)
        .collect();
    let Some((first, _)) = fresh.first() else {
        return Ok(());
    };
    // The last line kept links the new ones to it. After a gap (a phone keeps
    // only its newest entries) there is nothing to link to.
    let before = tx.one(
        "SELECT line FROM history WHERE phone = ? AND i = ?",
        params![id, first - 1],
        |row| Ok(row.get::<_, String>("line")?),
    )?;
    let old = usize::from(before.is_some());
    let chain: Vec<String> = before
        .into_iter()
        .chain(fresh.iter().map(|(_, line)| line.to_string()))
        .collect();
    if let Chain::Broken { position, .. } = eventlog::verify(&chain) {
        let entry = fresh[position.saturating_sub(old).min(fresh.len() - 1)].0;
        tx.run(
            "UPDATE phone SET chain_broken = COALESCE(chain_broken, ?) WHERE id = ?",
            params![entry, id],
        )?;
        warn!(phone = id, entry, "history does not follow on");
    }
    for (index, line) in &fresh {
        tx.run(
            "INSERT OR IGNORE INTO history (phone, i, line) VALUES (?, ?, ?)",
            params![id, index, line],
        )?;
    }
    tx.run(
        "DELETE FROM history WHERE phone = ? AND i <= ?",
        params![id, history_from(tx, id)? - 1 - MAX_ENTRIES],
    )?;
    // Entries are short, unless a phone is out to fill the disk. Then the oldest go too.
    tx.run(
        "DELETE FROM history WHERE phone = ?1 AND i <= (SELECT MAX(i) FROM \
         (SELECT i, SUM(length(line)) OVER (ORDER BY i DESC) AS size FROM history WHERE phone = ?1) WHERE size > ?2)",
        params![id, MAX_HISTORY],
    )?;
    Ok(())
}

fn phone(row: &Row) -> Result<Phone> {
    let overview = match row.get::<_, Option<String>>("overview")? {
        Some(text) => Overview::parse(&decode(&text)?),
        None => None,
    };
    Ok(Phone {
        id: row.get("id")?,
        device_id: row.get("device_id")?,
        link_key: row.get("link_key")?,
        alias: row.get("alias")?,
        account: row.get("account")?,
        device: Device::parse(&decode(&row.get::<_, String>("device")?)?),
        asked: row.get("asked")?,
        joined: row.get("joined")?,
        last_seq: row.get("last_seq")?,
        last_heard: row.get("last_heard")?,
        clock_ahead: row.get("clock_ahead")?,
        report: overview.map(|overview| Report {
            status: PhoneStatus::parse(&overview.status),
            config: overview
                .config
                .as_ref()
                .and_then(|config| Config::from_value(config).ok()),
            overview,
        }),
        waiting: row.get("waiting")?,
        chain_broken: row.get("chain_broken")?,
    })
}

fn encode(value: &Value) -> Result<String> {
    String::from_utf8(value.encode()?).map_err(|_| Problem::failed("canonical JSON is not text"))
}

fn decode(text: &str) -> Result<Value> {
    Ok(Value::parse(text.as_bytes())?)
}
