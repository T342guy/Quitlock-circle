//! What the server does with a phone's message (docs/protocol.md). A message
//! counts for nothing until its signature verifies, and then only for the
//! phone that joined with that key.

use quitlock_core::circle::{Ask, Device, Refusal, Reply, Request, SignedMessage, Sync, names};
use tracing::{info, warn};

use crate::group::Group;
use crate::limits::Rate;
use crate::meters;
use crate::problem::{Problem, Result};
use crate::store::{Account, Clock, DAY, HOUR, MINUTE};

const MAX_JOIN: usize = 16 * 1024;

/// Phones asking to join at one time.
const MOST_ASKING: usize = 50;

/// What is remembered from one message to the next.
pub struct PhoneDesk {
    joins: Rate,
    messages: Rate,
}

impl PhoneDesk {
    pub fn new(now: Clock) -> PhoneDesk {
        PhoneDesk {
            joins: Rate::new(10, HOUR, now.clone()),
            messages: Rate::new(120, MINUTE, now),
        }
    }
}

impl Group {
    /// The answer to `bytes` from the address `caller`, or None when they are
    /// no message at all.
    pub fn answer_phone(&self, bytes: &[u8], caller: &str) -> Result<Option<Reply>> {
        let Some(message) = SignedMessage::decode(bytes) else {
            return Ok(None);
        };
        if !message.verifies() {
            meters::BAD_SIGNATURES.add();
            warn!("message refused: its signature does not verify");
            return Ok(None);
        }
        let Some(request) = Request::parse(message.payload) else {
            return Ok(None);
        };
        // Anyone can ask to join, so what is kept of a request is small.
        if matches!(request.ask, Ask::Join { .. }) && bytes.len() > MAX_JOIN {
            return Ok(None);
        }
        let reply = if request.server != self.settings.address.name {
            Reply::Refused(Refusal::WrongServer)
        } else if let Ask::Join { alias, device } = &request.ask {
            self.join(&request, alias, device, &message.public_key, caller)?
        } else {
            self.known(&request, &message.public_key)?
        };
        if let Reply::Refused(why) = &reply {
            meters::PHONE_REFUSED.add();
            info!(op = request.ask.op(), why = why.as_str(), "phone refused");
        }
        Ok(Some(reply))
    }

    fn join(
        &self,
        request: &Request,
        alias: &str,
        device: &Device,
        link_key: &[u8; 32],
        caller: &str,
    ) -> Result<Reply> {
        let refuse = |why| Ok(Reply::Refused(why));
        if !self.about.is_open()? {
            return refuse(Refusal::Closed);
        }
        if !self.phone_desk.joins.allows(caller) {
            return refuse(Refusal::TooMany);
        }
        let seq = request.seq as i64;
        if (seq - self.now()).abs() > DAY {
            return refuse(Refusal::Stale);
        }
        let Some(alias) = names::nickname(alias) else {
            return refuse(Refusal::AliasInvalid);
        };
        self.db.tx(|_| {
            if self.phones.with_link_key(link_key)?.is_some() {
                return refuse(Refusal::Stale);
            }
            // A phone that joined before may ask again under its own name. A
            // leader still has to accept it, comparing the new join code.
            let before = self.phones.member(&request.device_id)?;
            let account = before.and_then(|phone| phone.account).unwrap_or_default();
            let (own, others): (Vec<_>, Vec<_>) = self
                .phones
                .asking()?
                .into_iter()
                .partition(|phone| phone.device_id == request.device_id);
            if others.len() >= MOST_ASKING {
                return refuse(Refusal::TooMany);
            }
            let asking = own.first().map_or("", |phone| &phone.id);
            if !self.accounts.is_free(&alias, &account, asking)? {
                return refuse(Refusal::AliasTaken);
            }
            self.phones
                .ask(&request.device_id, link_key, seq, device, &alias)?;
            Ok(Reply::Asked {
                group: self.about.name()?,
            })
        })
    }

    fn known(&self, request: &Request, link_key: &[u8; 32]) -> Result<Reply> {
        let refuse = |why| Ok(Reply::Refused(why));
        let seq = request.seq as i64;
        let first = match self.phones.with_link_key(link_key)? {
            Some(phone) if phone.device_id == request.device_id => phone,
            _ => return refuse(Refusal::UnknownPhone),
        };
        if !self.phone_desk.messages.allows(&first.id) {
            return refuse(Refusal::TooMany);
        }
        if request.ask == Ask::Leave {
            // Checked for replay too, though a phone that left is unknown anyway.
            if seq <= first.last_seq {
                return refuse(Refusal::Stale);
            }
            // Outside a transaction, so that what is deleted can be made final.
            self.phones.remove(&first.id)?;
            return Ok(Reply::Done);
        }
        self.db.tx(|_| {
            // Read again inside the transaction, so that no other request comes between.
            let Some(phone) = self.phones.with_link_key(link_key)? else {
                return refuse(Refusal::UnknownPhone);
            };
            if seq <= phone.last_seq {
                return refuse(Refusal::Stale);
            }
            self.phones.heard(&phone.id, seq)?;
            if phone.joined.is_none() {
                return Ok(Reply::Asked {
                    group: self.about.name()?,
                });
            }
            match &request.ask {
                Ask::Sync(sync) => {
                    meters::SYNCS.add();
                    meters::SYNC_TIME.time(|| self.sync(&phone.id, sync))
                }
                Ask::SendLog(lines) => {
                    self.phones.add_log(&phone.id, lines)?;
                    Ok(Reply::Done)
                }
                Ask::SignInCode => {
                    let (code, expires) = self.phones.new_code(&phone.id)?;
                    Ok(Reply::SignInCode {
                        alias: phone.alias,
                        code,
                        expires: expires as u64,
                    })
                }
                Ask::Join { .. } | Ask::Leave => Err(Problem::failed("this was handled above")),
            }
        })
    }

    fn sync(&self, id: &str, sync: &Sync) -> Result<Reply> {
        let history_from = self.phones.report(id, sync)?;
        self.mailbox.answer(id, &sync.answers)?;
        let phone = self
            .phones
            .find(id)?
            .ok_or_else(|| Problem::failed("a phone went away while it synced"))?;
        let items: Vec<_> = self
            .mailbox
            .open(id)?
            .into_iter()
            .map(|sent| sent.item)
            .collect();
        let signatures = self.mailbox.signatures_for(&phone)?;
        info!(
            phone = id,
            history = sync.history.len(),
            answers = sync.answers.len(),
            waiting = sync.waiting.is_some(),
            items = items.len(),
            signatures = signatures.is_some(),
            "phone synced"
        );
        Ok(Reply::Synced {
            group: self.about.name()?,
            alias: phone.alias,
            leaders: self
                .accounts
                .leaders()?
                .iter()
                .map(Account::to_leader)
                .collect(),
            items,
            signatures,
            history_from: history_from as u64,
        })
    }
}
