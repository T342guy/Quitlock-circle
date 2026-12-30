//! A group with leaders and phones, for tests. The server's clock and every
//! phone's are the same one, so that skipping time skips it for all.

#![allow(dead_code)] // Each test program uses a part of it.

pub mod phone;
pub mod web;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering::SeqCst};

use ed25519_dalek::{Signer, SigningKey};
use quitlock_circle::group::{self, Group};
use quitlock_circle::leader_desk::{Signed, waiting_payload};
use quitlock_circle::problem::{Problem, Result};
use quitlock_circle::settings::Settings;
use quitlock_circle::store::tokens::sha256;
use quitlock_circle::store::{Account, Database, Passwords, Phone};
use quitlock_core::circle::{Reply, Role, ServerAddress};
use quitlock_core::config::Config;

pub use phone::TestPhone;

/// What leaders sign in with.
pub const PASSWORD: &str = "correct horse battery";

/// A clock that moves only when told to, or runs on with the computer's.
#[derive(Clone)]
pub struct TestClock {
    skipped: Arc<AtomicI64>,
    runs: bool,
}

impl TestClock {
    pub fn standing() -> TestClock {
        TestClock {
            skipped: Arc::new(AtomicI64::new(1_800_000_000_000)),
            runs: false,
        }
    }

    pub fn running() -> TestClock {
        TestClock {
            skipped: Arc::new(AtomicI64::new(0)),
            runs: true,
        }
    }

    pub fn now(&self) -> i64 {
        self.skipped.load(SeqCst) + if self.runs { group::now() } else { 0 }
    }

    pub fn skip(&self, ms: i64) {
        self.skipped.fetch_add(ms, SeqCst);
    }
}

pub struct Rig {
    pub clock: TestClock,
    pub group: Arc<Group>,
}

impl Rig {
    pub fn new() -> Rig {
        Rig::over(Database::in_memory().unwrap(), "https://quitting.group.com")
    }

    pub fn over(db: Database, address: &str) -> Rig {
        let settings = Settings::at(ServerAddress::parse(address).unwrap());
        Rig::with(db, settings, TestClock::standing())
    }

    pub fn with(db: Database, settings: Settings, clock: TestClock) -> Rig {
        let now = clock.clone();
        // Passwords that take no time: how they are hashed has its own tests.
        let group = Group::with(
            settings,
            Arc::new(db),
            Passwords::costing(64, 1),
            Arc::new(move || now.now()),
        );
        Rig {
            clock,
            group: Arc::new(group),
        }
    }

    pub fn leader(&self, name: &str, role: Role) -> TestLeader {
        let group = self.group.clone();
        let password = group.passwords.create(PASSWORD).unwrap();
        let id = group
            .accounts
            .create(role, name, Some(&password))
            .unwrap()
            .id;
        let key = TestKey::of(name);
        group.accounts.set_key(&id, &key.public()).unwrap();
        TestLeader { group, key, id }
    }

    pub fn phone(&self, name: &str) -> TestPhone {
        TestPhone::new(name, self.group.clone(), self.clock.clone())
    }

    /// The server's view of `phone`.
    pub fn seen(&self, phone: &TestPhone) -> Phone {
        let found = self.group.phones.with_link_key(&phone.link_key()).unwrap();
        found.expect("the server does not know this phone")
    }

    /// Lets `phone` in, with `leader` as its first partner.
    pub fn join(&self, phone: &mut TestPhone, leader: &TestLeader) {
        assert!(matches!(phone.join(), Reply::Asked { .. }));
        let asking = self.group.phones.asking().unwrap();
        let asked = asking.iter().find(|it| it.alias == phone.name).unwrap();
        leader.accept(asked).unwrap();
        assert!(matches!(phone.sync(), Reply::Synced { .. }));
        phone.accept_all();
        phone.sync();
    }
}

/// A key made from a public label, never a real one: the same as the
/// simulated phone's `SimKey` of that name.
pub struct TestKey(SigningKey);

impl TestKey {
    pub fn of(label: &str) -> TestKey {
        let seed = sha256(format!("quitlock circle simulated key: {label}").as_bytes());
        TestKey(SigningKey::from_bytes(&seed))
    }

    pub fn public(&self) -> [u8; 32] {
        self.0.verifying_key().to_bytes()
    }

    /// A signature over a bundle's payload, as a browser makes it.
    pub fn sign(&self, payload: &[u8]) -> [u8; 64] {
        self.sign_raw(&[b"QuitLock bundle v1\0", payload].concat())
    }

    pub fn sign_raw(&self, message: &[u8]) -> [u8; 64] {
        self.0.sign(message).to_bytes()
    }

    pub fn signed(&self, payload: Vec<u8>) -> Signed {
        Signed {
            signature: self.sign(&payload),
            payload,
        }
    }
}

/// A leader with a browser: their account, and the key it keeps.
pub struct TestLeader {
    group: Arc<Group>,
    pub key: TestKey,
    pub id: String,
}

impl TestLeader {
    pub fn account(&self) -> Account {
        self.group.accounts.find(&self.id).unwrap().unwrap()
    }

    pub fn accept(&self, phone: &Phone) -> Result<()> {
        let desk = self.group.leader_desk();
        let payload = desk.partner_payload(phone, &self.account())?;
        desk.accept(&self.account(), &phone.id, &self.key.signed(payload))
    }

    pub fn ask_to_be_partner(&self, phone: &Phone) -> Result<()> {
        let desk = self.group.leader_desk();
        let payload = desk.partner_payload(phone, &self.account())?;
        desk.become_partner(&self.account(), phone, &self.key.signed(payload))
    }

    pub fn suggest(&self, phone: &Phone, proposed: &Config, signed: bool) -> Result<()> {
        let desk = self.group.leader_desk();
        let payload = desk.suggestion_payload(phone, proposed)?;
        let signature = signed.then(|| self.key.sign(&payload));
        desk.suggest(&self.account(), phone, payload, signature, "")
    }

    pub fn approve(&self, phone: &Phone) -> Result<()> {
        let payload = waiting_payload(phone).expect("nothing waits");
        let (shown, signature) = (sha256(&payload), self.key.sign(&payload));
        let desk = self.group.leader_desk();
        desk.approve(&self.account(), phone, &shown, signature)
    }
}

/// `result` was refused in plain words, and which.
#[track_caller]
pub fn refusal<T>(result: Result<T>) -> String {
    match result {
        Err(Problem::Plain(why)) => why,
        Err(other) => panic!("failed instead of being refused: {other}"),
        Ok(_) => panic!("was not refused"),
    }
}

/// `config` with another delay.
pub fn with_delay(config: &Config, tier: &str) -> Config {
    let tiers = quitlock_core::config::TIERS;
    let delay_tier = tiers.iter().position(|(name, _)| *name == tier).unwrap();
    Config {
        delay_tier,
        ..config.clone()
    }
}

/// The names of everyone with an account in the data folder.
pub fn names_in(data: &Path) -> Vec<String> {
    let db = Database::open(data).unwrap();
    db.tx(|tx| {
        tx.all(
            "SELECT nickname FROM account ORDER BY nickname",
            [],
            |row| Ok(row.get(0)?),
        )
    })
    .unwrap()
}
