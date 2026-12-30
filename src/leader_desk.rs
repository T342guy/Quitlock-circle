//! What leaders and members do on the web. The server only prepares a change
//! and passes it on: each one is signed in the leader's browser, checked here
//! before it is kept, and judged again by the phone.

use quitlock_core::bundle::{self, Body, Envelope, ParsedPayload, Role as KeyRole, Signature};
use quitlock_core::circle::{self, ItemKind, LIFETIME_MS, Role};
use quitlock_core::config::Config;
use tracing::{info, warn};

use crate::group::Group;
use crate::meters;
use crate::problem::{Problem, Result};
use crate::store::mailbox::{self, Letter, MAX_NOTE};
use crate::store::{Account, HOUR, Phone, tokens};

/// How long a page with something to sign can stay open.
const PAGE: i64 = HOUR;

/// Signed bytes as a browser sent them back: nothing in them is known to be
/// true yet.
pub struct Signed {
    pub payload: Vec<u8>,
    pub signature: [u8; 64],
}

pub struct LeaderDesk<'g>(pub(crate) &'g Group);

impl LeaderDesk<'_> {
    /// What a leader signs to become a partner on `phone`.
    pub fn partner_payload(&self, phone: &Phone, leader: &Account) -> Result<Vec<u8>> {
        let now = self.0.now() as u64;
        Ok(circle::add_partner(phone.device_id, key_of(leader)?, now)?)
    }

    /// Lets a phone in, and leaves the leader's `key_add` for its member to
    /// approve.
    pub fn accept(&self, leader: &Account, phone: &str, signed: &Signed) -> Result<()> {
        let group = self.0;
        group.db.tx(|tx| {
            let phone = self.asking(phone)?;
            let bundle = self.partner_bundle(leader, &phone, signed)?;
            let before = group.phones.member(&phone.device_id)?;
            let account = before.as_ref().and_then(|it| it.account.as_deref());
            if !group
                .accounts
                .is_free(&phone.alias, account.unwrap_or_default(), &phone.id)?
            {
                return Err(Problem::plain(
                    "Someone in this group already goes by that name. Decline this request and ask for another alias.",
                ));
            }
            // The request holds its alias against others. It must not hold it
            // against its own account.
            let set_alias = "UPDATE phone SET alias = ? WHERE id = ?";
            tx.run(set_alias, ["", &phone.id])?;
            let account = match (&before, account) {
                // The same phone, back with a new link: its member keeps their
                // account and password.
                (Some(before), Some(account)) => {
                    tx.run("DELETE FROM phone WHERE id = ?", [&before.id])?;
                    group.accounts.rename(account, &phone.alias)?;
                    account.to_string()
                }
                _ => group.accounts.create(Role::Member, &phone.alias, None)?.id,
            };
            tx.run(set_alias, [&phone.alias, &phone.id])?;
            group.phones.join(&phone.id, &account)?;
            self.leave(&phone, ItemKind::AddLeader, Some(leader), Some(bundle), "")?;
            info!(phone = phone.id, by = leader.id, again = before.is_some(), "phone accepted");
            Ok(())
        })
    }

    pub fn decline(&self, phone: &str) -> Result<()> {
        let phone = self.asking(phone)?;
        self.0.phones.remove(&phone.id)
    }

    fn asking(&self, phone: &str) -> Result<Phone> {
        self.0
            .phones
            .find(phone)?
            .filter(|phone| phone.joined.is_none())
            .ok_or_else(|| Problem::plain("That request is no longer there."))
    }

    /// Asks the member of a phone already in the group to add `leader` as a
    /// partner.
    pub fn become_partner(&self, leader: &Account, phone: &Phone, signed: &Signed) -> Result<()> {
        if phone.has_partner(Some(key_of(leader)?)) {
            return Err(Problem::plain("You are already a partner on this phone."));
        }
        if self.has_asked(leader, phone)? {
            return Err(Problem::plain(
                "You have already asked. It is waiting on the phone.",
            ));
        }
        let bundle = self.partner_bundle(leader, phone, signed)?;
        self.leave(phone, ItemKind::AddLeader, Some(leader), Some(bundle), "")
    }

    /// Whether the leader's request to become a partner is waiting on `phone`.
    pub fn has_asked(&self, leader: &Account, phone: &Phone) -> Result<bool> {
        Ok(self.0.mailbox.open(&phone.id)?.iter().any(|sent| {
            sent.item.kind == ItemKind::AddLeader && sent.item.from.as_ref() == Some(&leader.id)
        }))
    }

    fn partner_bundle(&self, leader: &Account, phone: &Phone, signed: &Signed) -> Result<Vec<u8>> {
        let own = key_of(leader)?;
        match self.fresh(&signed.payload, phone)?.body {
            Body::KeyAdd {
                public_key,
                role: KeyRole::Partner,
            } if public_key == *own => self.checked(leader, signed),
            _ => Err(not_what_was_shown()),
        }
    }

    /// What a suggestion to change the config of `phone` to `proposed` says,
    /// for signing. Checked as the phone will check it.
    pub fn suggestion_payload(&self, phone: &Phone, proposed: &Config) -> Result<Vec<u8>> {
        let current = current_config(phone)?;
        let value = proposed.to_value();
        if Config::from_value(&value).is_err() {
            return Err(Problem::plain(
                "The phone would refuse these settings. Check the host names, app names and sites.",
            ));
        }
        if phone.config().is_some_and(|now| now.to_value() == value) {
            return Err(Problem::plain("Nothing would change."));
        }
        let now = self.0.now() as u64;
        Ok(circle::change_config(
            phone.device_id,
            current,
            &value,
            now,
        )?)
    }

    /// Leaves a suggestion for a phone. A leader who is a partner there signs
    /// it, so it counts as their approval too. Otherwise it is a draft.
    pub fn suggest(
        &self,
        sender: &Account,
        phone: &Phone,
        payload: Vec<u8>,
        signature: Option<[u8; 64]>,
        note: &str,
    ) -> Result<()> {
        let Body::Config { config, replaces } = self.fresh(&payload, phone)?.body else {
            return Err(not_what_was_shown());
        };
        if replaces.as_ref() != Some(current_config(phone)?) {
            return Err(Problem::plain(
                "The phone's settings have changed since this page was made. Start again from the new ones.",
            ));
        }
        if Config::from_value(&config).is_err() {
            return Err(not_what_was_shown());
        }
        let bundle = match signature {
            None => Envelope::new(payload).encode(),
            Some(signature) => {
                if !phone.has_partner(sender.public_key.as_ref()) {
                    return Err(Problem::plain(
                        "You are not a partner on this phone, so your signature would not count.",
                    ));
                }
                self.checked(sender, &Signed { payload, signature })?
            }
        };
        let from = sender.role.leads().then_some(sender);
        self.leave(phone, ItemKind::Suggestion, from, Some(bundle), note)
    }

    pub fn ask_for_log(&self, leader: &Account, phone: &Phone, note: &str) -> Result<()> {
        let open = self.0.mailbox.open(&phone.id)?;
        if open.iter().any(|it| it.item.kind == ItemKind::LogRequest) {
            return Err(Problem::plain(
                "The phone has already been asked for its log.",
            ));
        }
        self.leave(phone, ItemKind::LogRequest, Some(leader), None, note)
    }

    fn leave(
        &self,
        phone: &Phone,
        kind: ItemKind,
        sender: Option<&Account>,
        bundle: Option<Vec<u8>>,
        note: &str,
    ) -> Result<()> {
        let letter = Letter {
            kind,
            sender: sender.map(|leader| leader.id.as_str()),
            bundle,
            note: &tidy_note(note),
            expires: self.0.now() + LIFETIME_MS as i64,
        };
        self.0.mailbox.send(&phone.id, &letter)
    }

    /// Adds the leader's signature to the change waiting on `phone`. `shown`
    /// is the hash of the payload the page showed.
    pub fn approve(
        &self,
        leader: &Account,
        phone: &Phone,
        shown: &[u8; 32],
        signature: [u8; 64],
    ) -> Result<()> {
        let payload = waiting_payload(phone)
            .filter(|payload| tokens::sha256(payload) == *shown)
            .ok_or_else(|| {
                Problem::plain(
                    "The change on the phone is not the one this page showed any more. Look at it again.",
                )
            })?;
        if let Some(why) = self.problem_with_approving(leader, phone)? {
            return Err(Problem::plain(why));
        }
        let signed = Signed { payload, signature };
        let entry = self.verified(leader, &signed)?;
        self.0.mailbox.approve(&phone.id, &signed.payload, &entry)?;
        info!(phone = phone.id, by = leader.id, "change approved");
        Ok(())
    }

    /// Why the leader cannot approve what waits on `phone`, in words, or None
    /// if they can.
    pub fn problem_with_approving(
        &self,
        leader: &Account,
        phone: &Phone,
    ) -> Result<Option<&'static str>> {
        let Some(payload) = waiting_payload(phone) else {
            return Ok(Some("Nothing is waiting on this phone."));
        };
        let Ok(parsed) = bundle::parse_payload(&payload) else {
            return Ok(Some(
                "This change cannot be read here. Approve it in the QuitLock desktop app.",
            ));
        };
        let needs_partner = phone
            .status()
            .and_then(|status| status.waiting.as_ref())
            .is_some_and(|waiting| waiting.needs.iter().any(|role| role == "partner"));
        Ok(if leader.public_key.is_none() {
            Some("Make your key first, on your account page.")
        } else if !phone.has_partner(leader.public_key.as_ref()) {
            Some("You are not a partner on this phone.")
        } else if parsed.device_id != phone.device_id {
            Some("This change is for another phone.")
        } else if parsed.expires as i64 <= self.0.now() {
            Some("It has expired.")
        } else if matches!(
            parsed.body,
            Body::Update { .. } | Body::PhoneSecret { .. } | Body::Enrol { .. }
        ) {
            Some("It does not need a partner.")
        } else if self.has_approved(leader, phone)? {
            Some("You have approved it.")
        } else if !needs_partner {
            Some("It needs no more partners.")
        } else {
            None
        })
    }

    pub fn can_approve(&self, leader: &Account, phone: &Phone) -> Result<bool> {
        Ok(self.problem_with_approving(leader, phone)?.is_none())
    }

    pub fn has_approved(&self, leader: &Account, phone: &Phone) -> Result<bool> {
        let waiting = phone.waiting.as_deref().and_then(mailbox::envelope_of);
        let (Some(key), Some(waiting)) = (&leader.public_key, waiting) else {
            return Ok(false);
        };
        let id = bundle::key_id(key);
        Ok(waiting.signatures.iter().any(|it| it.key_id == id)
            || self
                .0
                .mailbox
                .has_signed(&phone.id, &waiting.payload, key)?)
    }

    /// `payload` as made by this server a short while ago, for `phone`. It
    /// comes back from a browser, so all of it is checked.
    fn fresh(&self, payload: &[u8], phone: &Phone) -> Result<ParsedPayload> {
        let parsed = bundle::parse_payload(payload).map_err(|_| not_what_was_shown())?;
        if parsed.device_id != phone.device_id {
            return Err(not_what_was_shown());
        }
        let age = self.0.now() - parsed.seq as i64;
        if !(0..=PAGE).contains(&age) || parsed.expires != parsed.seq + LIFETIME_MS {
            return Err(Problem::plain(
                "This page was open for too long. Reload it and try again.",
            ));
        }
        Ok(parsed)
    }

    /// The bundle of what a leader signed, once their signature verifies.
    fn checked(&self, leader: &Account, signed: &Signed) -> Result<Vec<u8>> {
        let signature = self.verified(leader, signed)?;
        let mut envelope = Envelope::new(signed.payload.clone());
        envelope.signatures.push(signature);
        Ok(envelope.encode())
    }

    fn verified(&self, leader: &Account, signed: &Signed) -> Result<Signature> {
        let key = key_of(leader)?;
        let signature = Signature {
            key_id: bundle::key_id(key),
            signature: signed.signature,
        };
        if !bundle::signature_is_valid(&signed.payload, key, &signature) {
            meters::BAD_SIGNATURES.add();
            warn!(
                account = leader.id,
                "signature from a browser does not verify"
            );
            return Err(Problem::plain(
                "This browser's key is not the one the group knows for you. Restore your key from its recovery phrase.",
            ));
        }
        meters::APPROVALS.add();
        Ok(signature)
    }
}

/// The exact bytes of the change waiting on `phone`, for signing.
pub fn waiting_payload(phone: &Phone) -> Option<Vec<u8>> {
    phone.waiting.as_deref().and_then(mailbox::payload_of)
}

/// The phone's config as it sent it, which a change must name.
fn current_config(phone: &Phone) -> Result<&quitlock_core::cjson::Value> {
    phone
        .report
        .as_ref()
        .and_then(|report| report.overview.config.as_ref())
        .ok_or_else(|| Problem::plain("This phone has not reported its settings yet."))
}

fn key_of(leader: &Account) -> Result<&[u8; 32]> {
    leader
        .public_key
        .as_ref()
        .ok_or_else(|| Problem::plain("Make your key first, on your account page."))
}

fn not_what_was_shown() -> Problem {
    Problem::plain("That is not what this page offered. Reload it and try again.")
}

/// A note on one line, without characters nobody can see.
fn tidy_note(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NOTE)
        .collect()
}
