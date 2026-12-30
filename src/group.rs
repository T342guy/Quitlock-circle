//! Everything the server is made of, put together once and passed around.

use std::sync::Arc;

use crate::leader_desk::LeaderDesk;
use crate::phone_desk::PhoneDesk;
use crate::settings::Settings;
use crate::store::{Access, Accounts, Clock, Database, GroupSettings, Mailbox, Passwords, Phones};

pub struct Group {
    pub settings: Settings,
    pub db: Arc<Database>,
    pub passwords: Passwords,
    pub now: Clock,
    pub accounts: Accounts,
    pub access: Access,
    pub about: GroupSettings,
    pub phones: Phones,
    pub mailbox: Mailbox,
    pub(crate) phone_desk: PhoneDesk,
    pub started: i64,
}

impl Group {
    /// A server with this computer's own clock.
    pub fn new(settings: Settings, db: Database) -> Group {
        Group::with(settings, Arc::new(db), Passwords::default(), Arc::new(now))
    }

    /// Tests bring a clock they can turn, and passwords that are quick to check.
    pub fn with(settings: Settings, db: Arc<Database>, passwords: Passwords, now: Clock) -> Group {
        Group {
            settings,
            passwords,
            accounts: Accounts::new(db.clone(), now.clone()),
            access: Access::new(db.clone(), now.clone()),
            about: GroupSettings::new(db.clone()),
            phones: Phones::new(db.clone(), now.clone()),
            mailbox: Mailbox::new(db.clone(), now.clone()),
            phone_desk: PhoneDesk::new(now.clone()),
            started: now(),
            db,
            now,
        }
    }

    pub fn now(&self) -> i64 {
        (self.now)()
    }

    /// What leaders and members do on the web.
    pub fn leader_desk(&self) -> LeaderDesk<'_> {
        LeaderDesk(self)
    }
}

/// This computer's clock, in ms.
pub fn now() -> i64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    // Before 1970 nothing here works; a clock that far off is set soon after starting.
    since.map_or(0, |it| it.as_millis() as i64)
}
