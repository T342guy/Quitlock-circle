//! One request from a browser: who it is from, what it asks, and how it is
//! answered.

use std::collections::BTreeMap;

use quitlock_core::circle::{Role, fields};

use super::site::Site;
use crate::group::Group;
use crate::leader_desk::{LeaderDesk, Signed};
use crate::problem::{Problem, Result};
use crate::store::access::{CONFIRMED, KEY_SETUP};
use crate::store::{Account, Phone, Session};

pub enum Answer {
    Page {
        html: String,
        status: u16,
    },
    /// Look at this path next. Every change ends with this, so that reloading
    /// does not repeat it.
    Go(String),
    Download {
        name: String,
        text: String,
    },
}

/// Said once, on the next page a person sees.
pub struct Notice {
    pub text: String,
    pub good: bool,
}

pub type Fields = BTreeMap<String, String>;

/// What a request asks for, with nothing of HTTP left in it.
#[derive(Default)]
pub struct Asked {
    pub path: Fields,
    pub query: Fields,
    pub form: Fields,
    /// The caller's address, for slowing down guesses.
    pub caller: String,
    /// The session cookie.
    pub token: Option<String>,
}

pub struct Visit<'s> {
    pub site: &'s Site,
    pub group: &'s Group,
    pub asked: Asked,
    session: Option<Session>,
    pub account: Option<Account>,
    /// The cookie to send back: a new token, "" to remove it, or None to
    /// leave it as it is.
    pub cookie: Option<String>,
}

impl<'s> Visit<'s> {
    pub fn new(site: &'s Site, asked: Asked) -> Result<Visit<'s>> {
        let group: &Group = &site.group;
        let session = match &asked.token {
            Some(token) => group.access.session(token)?,
            None => None,
        };
        let account = match &session {
            Some(session) => group.accounts.find(&session.account)?,
            None => None,
        };
        Ok(Visit {
            site,
            group,
            asked,
            session,
            account,
            cookie: None,
        })
    }

    /// The person signed in. Only pages that need one ask.
    pub fn me(&self) -> Result<&Account> {
        self.account.as_ref().ok_or(Problem::NotFound)
    }

    pub fn is_admin(&self) -> bool {
        self.account
            .as_ref()
            .is_some_and(|me| me.role == Role::Admin)
    }

    pub fn leads(&self) -> bool {
        self.account.as_ref().is_some_and(|me| me.role.leads())
    }

    /// The public key of whoever is signed in.
    pub fn my_key(&self) -> Option<&[u8; 32]> {
        self.account.as_ref()?.public_key.as_ref()
    }

    pub fn now(&self) -> i64 {
        self.group.now()
    }

    pub fn desk(&self) -> LeaderDesk<'_> {
        self.group.leader_desk()
    }

    pub fn path(&self, name: &str) -> Result<&str> {
        self.asked
            .path
            .get(name)
            .map(String::as_str)
            .ok_or(Problem::NotFound)
    }

    pub fn form(&self, name: &str) -> &str {
        self.asked.form.get(name).map_or("", String::as_str)
    }

    /// Whether the form has this field at all: a tick box is sent only when
    /// it is ticked.
    pub fn has(&self, name: &str) -> bool {
        self.asked.form.contains_key(name)
    }

    /// Bytes a script filled in, as hex.
    pub fn bytes<const N: usize>(&self, name: &str) -> Option<[u8; N]> {
        fields::from_hex(self.form(name))?.try_into().ok()
    }

    /// The payload that comes back from a page, signed or not.
    pub fn payload(&self) -> Result<Vec<u8>> {
        fields::from_hex(self.form("payload"))
            .filter(|bytes| !bytes.is_empty())
            .ok_or_else(not_signed)
    }

    pub fn signature(&self) -> Result<[u8; 64]> {
        self.bytes("signature").ok_or_else(not_signed)
    }

    pub fn signed(&self) -> Result<Signed> {
        Ok(Signed {
            payload: self.payload()?,
            signature: self.signature()?,
        })
    }

    pub fn sign_in(&mut self, account: &str) -> Result<()> {
        // A new session for a new person, always.
        self.end_session()?;
        self.cookie = Some(self.group.access.start(account)?);
        Ok(())
    }

    pub fn sign_out(&mut self) -> Result<()> {
        self.end_session()?;
        self.cookie = Some(String::new());
        Ok(())
    }

    fn end_session(&self) -> Result<()> {
        match &self.asked.token {
            Some(token) => self.group.access.end(token),
            None => Ok(()),
        }
    }

    /// Says `text` on the next page.
    pub fn say(&self, text: impl Into<String>) {
        self.leave_notice(text.into(), true);
    }

    pub fn complain(&self, text: impl Into<String>) {
        self.leave_notice(text.into(), false);
    }

    fn leave_notice(&self, text: String, good: bool) {
        let new = self.cookie.as_ref().filter(|token| !token.is_empty());
        if let Some(token) = new.or(self.asked.token.as_ref()) {
            self.site.notices.put(token, Notice { text, good });
        }
    }

    pub fn take_notice(&self) -> Option<Notice> {
        self.site.notices.take(self.asked.token.as_ref()?)
    }

    /// Whether the password must be typed again before signing or changing
    /// how someone gets in.
    pub fn must_confirm(&self) -> bool {
        self.confirmed_longer_ago_than(CONFIRMED)
    }

    /// Whether the password must be typed before starting on a key. With half
    /// the time gone, writing the words down could take longer than the rest.
    pub fn must_confirm_for_key(&self) -> bool {
        self.confirmed_longer_ago_than(KEY_SETUP / 2)
    }

    pub fn took_too_long_for_key(&self) -> bool {
        self.confirmed_longer_ago_than(KEY_SETUP)
    }

    fn confirmed_longer_ago_than(&self, time: i64) -> bool {
        self.session
            .as_ref()
            .is_none_or(|session| self.now() - session.confirmed > time)
    }

    /// Checks the password typed with this form, if one is needed.
    pub fn confirm(&self) -> Result<()> {
        match self.must_confirm() {
            true => self.confirm_now(),
            false => Ok(()),
        }
    }

    /// Checks the password typed with this form.
    pub fn confirm_now(&self) -> Result<()> {
        self.check_password(self.me()?, self.form("password"))?;
        match &self.asked.token {
            Some(token) => self.group.access.confirm(token),
            None => Ok(()),
        }
    }

    /// Refuses unless `typed` is the account's password. Wrong ones are
    /// slowed down.
    pub fn check_password(&self, account: &Account, typed: &str) -> Result<()> {
        let key = format!("{} {}", self.asked.caller, account.id);
        self.site.guard(&key)?;
        let stored = self.group.accounts.password(&account.id)?;
        if !self.group.passwords.matches(stored.as_ref(), typed)? {
            self.site.guesses.failed(&key);
            return Err(Problem::plain("That is not your password."));
        }
        self.site.guesses.worked(&key);
        Ok(())
    }

    /// The phone in the path, if this person may see it: a leader every one,
    /// a member their own.
    pub fn phone(&self) -> Result<Phone> {
        let me = self.me()?;
        self.group
            .phones
            .find(self.path("phone")?)?
            .filter(|phone| phone.joined.is_some())
            .filter(|phone| me.role.leads() || phone.account.as_ref() == Some(&me.id))
            .ok_or(Problem::NotFound)
    }
}

fn not_signed() -> Problem {
    Problem::plain(
        "This page did not sign anything. Turn JavaScript on, and check that this browser has your key.",
    )
}
