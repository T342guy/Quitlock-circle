//! What waits for a phone: things its member accepts or declines there, and
//! leaders' signatures for the change already waiting on it.

use std::sync::Arc;

use quitlock_core::bundle::{self, Envelope, Signature};
use quitlock_core::circle::{Answer, Item, ItemKind, Step};
use rusqlite::{Row, params};
use tracing::info;

use super::{Clock, Database, Phone, tokens};
use crate::problem::{Problem, Result};

const MAX_OPEN: i64 = 10;
pub const MAX_NOTE: usize = 300;

/// An item with what became of it.
pub struct SentItem {
    pub item: Item,
    pub by_member: bool,
    pub created: i64,
    pub expires: i64,
    /// None until the member answers.
    pub step: Option<Step>,
    pub code: String,
    pub answered: Option<i64>,
}

/// Something to leave for a phone.
pub struct Letter<'l> {
    pub kind: ItemKind,
    /// None when the member sent it themself, on the web.
    pub sender: Option<&'l str>,
    pub bundle: Option<Vec<u8>>,
    pub note: &'l str,
    pub expires: i64,
}

pub struct Mailbox {
    db: Arc<Database>,
    now: Clock,
}

impl Mailbox {
    pub fn new(db: Arc<Database>, now: Clock) -> Mailbox {
        Mailbox { db, now }
    }

    pub fn send(&self, phone: &str, letter: &Letter) -> Result<()> {
        let now = (self.now)();
        self.db.tx(|tx| {
            let open = tx.count(
                "SELECT COUNT(*) FROM item WHERE phone = ? AND step IS NULL AND expires > ?",
                params![phone, now],
            )?;
            if open >= MAX_OPEN {
                return Err(Problem::Plain(format!(
                    "There are already {MAX_OPEN} things waiting for an answer on this phone. Take one back first."
                )));
            }
            let id = tokens::id();
            let by_member = letter.sender.is_none();
            tx.run(
                "INSERT INTO item (id, phone, kind, sender, by_member, bundle, note, created, expires) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    id, phone, letter.kind.as_str(), letter.sender, by_member, letter.bundle, letter.note, now, letter.expires
                ],
            )?;
            info!(phone, item = id, kind = letter.kind.as_str(), by_member, "left for a phone");
            Ok(())
        })
    }

    /// What a phone has yet to answer. Anything whose sender has left the
    /// group is not delivered.
    pub fn open(&self, phone: &str) -> Result<Vec<SentItem>> {
        self.db.tx(|tx| {
            tx.all(
                "SELECT * FROM item WHERE phone = ? AND step IS NULL AND expires > ? AND (by_member = 1 OR sender IS NOT NULL) ORDER BY created",
                params![phone, (self.now)()],
                sent,
            )
        })
    }

    /// The newest items, answered or not.
    pub fn recent(&self, phone: &str) -> Result<Vec<SentItem>> {
        self.db.tx(|tx| {
            tx.all(
                "SELECT * FROM item WHERE phone = ? ORDER BY created DESC LIMIT 20",
                [phone],
                sent,
            )
        })
    }

    pub fn answer(&self, phone: &str, answers: &[Answer]) -> Result<()> {
        self.db.tx(|tx| {
            for Answer { item, step, code } in answers {
                let code: String = code.chars().take(40).collect();
                let changed = tx.run(
                    "UPDATE item SET step = ?, code = ?, answered = ? WHERE id = ? AND phone = ? AND step IS NULL",
                    params![step.as_str(), code, (self.now)(), item, phone],
                )?;
                if changed == 1 {
                    // Not the code: it is whatever the phone wrote there.
                    info!(phone, item, step = step.as_str(), "answered");
                }
            }
            Ok(())
        })
    }

    /// Takes an unanswered item back. A phone that already has it drops it
    /// at its next sync.
    pub fn take_back(&self, phone: &str, id: &str) -> Result<()> {
        self.db.tx(|tx| {
            let gone = tx.run(
                "DELETE FROM item WHERE id = ? AND phone = ? AND step IS NULL",
                [id, phone],
            )?;
            if gone == 0 {
                return Err(Problem::plain("That was already answered."));
            }
            info!(phone, item = id, "taken back");
            Ok(())
        })
    }

    /// Keeps a leader's signature over the payload waiting on the phone. The
    /// caller has verified it.
    pub fn approve(&self, phone: &str, payload: &[u8], signature: &Signature) -> Result<()> {
        self.db.tx(|tx| {
            tx.run(
                "INSERT OR REPLACE INTO approval (phone, payload_hash, key_id, signature, created) VALUES (?, ?, ?, ?, ?)",
                params![phone, tokens::sha256(payload), signature.key_id, signature.signature, (self.now)()],
            )?;
            Ok(())
        })
    }

    /// The signatures over `payload` given here.
    pub fn signatures(&self, phone: &str, payload: &[u8]) -> Result<Vec<Signature>> {
        self.db.tx(|tx| {
            tx.all(
                "SELECT key_id, signature FROM approval WHERE phone = ? AND payload_hash = ?",
                params![phone, tokens::sha256(payload)],
                |row| {
                    Ok(Signature {
                        key_id: row.get("key_id")?,
                        signature: row.get("signature")?,
                    })
                },
            )
        })
    }

    /// Whether `key` has signed `payload` here.
    pub fn has_signed(&self, phone: &str, payload: &[u8], key: &[u8; 32]) -> Result<bool> {
        let id = bundle::key_id(key);
        Ok(self
            .signatures(phone, payload)?
            .iter()
            .any(|signature| signature.key_id == id))
    }

    /// The waiting change of `phone` with the signatures given here that it
    /// lacks, or None when there are none. Only from keys the phone has as
    /// partners: it refuses a bundle with any signature it does not know.
    pub fn signatures_for(&self, phone: &Phone) -> Result<Option<Vec<u8>>> {
        let Some(waiting) = phone.waiting.as_deref().and_then(envelope_of) else {
            return Ok(None);
        };
        let known: Vec<_> = phone.partner_keys().iter().map(bundle::key_id).collect();
        let mut signatures = self.signatures(&phone.id, &waiting.payload)?;
        signatures.retain(|new| {
            known.contains(&new.key_id)
                && waiting
                    .signatures
                    .iter()
                    .all(|had| had.key_id != new.key_id)
        });
        if signatures.is_empty() {
            return Ok(None);
        }
        let payload = waiting.payload;
        Ok(Some(
            Envelope {
                payload,
                signatures,
            }
            .encode(),
        ))
    }
}

/// The bundle a phone reported as waiting.
pub fn envelope_of(bytes: &[u8]) -> Option<Envelope> {
    Envelope::decode(bytes).ok().map(|(envelope, _)| envelope)
}

pub fn payload_of(bytes: &[u8]) -> Option<Vec<u8>> {
    envelope_of(bytes).map(|envelope| envelope.payload)
}

fn sent(row: &Row) -> Result<SentItem> {
    let step: Option<String> = row.get("step")?;
    Ok(SentItem {
        item: Item {
            id: row.get("id")?,
            kind: ItemKind::parse(&row.get::<_, String>("kind")?)
                .ok_or_else(|| Problem::failed("an item is of no kind this version knows"))?,
            from: row.get("sender")?,
            bundle: row.get("bundle")?,
            note: row.get("note")?,
        },
        by_member: row.get("by_member")?,
        created: row.get("created")?,
        expires: row.get("expires")?,
        step: step.as_deref().and_then(Step::parse),
        code: row.get::<_, Option<String>>("code")?.unwrap_or_default(),
        answered: row.get("answered")?,
    })
}
