//! Web passwords, hashed with QuitLock's own Argon2id.

use std::time::Duration;

use parking_lot::{Condvar, Mutex};
use quitlock_core::phone_secret;
use unicode_normalization::UnicodeNormalization;

use super::tokens;
use crate::problem::{Problem, Result};

pub const MIN: usize = 12;
pub const MAX: usize = 200;

/// A password as stored.
#[derive(Clone)]
pub struct StoredPassword {
    pub salt: [u8; 16],
    pub hash: [u8; 32],
    pub memory_kib: u32,
    pub passes: u32,
}

pub struct Passwords {
    memory_kib: u32,
    passes: u32,
    /// How many are being hashed. Each takes 64 MiB, so only [`AT_ONCE`] at
    /// a time: sign-ins cannot use up the memory.
    busy: Mutex<usize>,
    free: Condvar,
}

const AT_ONCE: usize = 2;
const PATIENCE: Duration = Duration::from_secs(10);

impl Default for Passwords {
    /// 64 MiB and 3 passes, as QuitLock uses for a key.
    fn default() -> Passwords {
        Passwords::costing(64 * 1024, 3)
    }
}

impl Passwords {
    /// Tests use less than the default.
    pub fn costing(memory_kib: u32, passes: u32) -> Passwords {
        Passwords {
            memory_kib,
            passes,
            busy: Mutex::new(0),
            free: Condvar::new(),
        }
    }

    pub fn create(&self, password: &str) -> Result<StoredPassword> {
        let salt = tokens::random();
        Ok(StoredPassword {
            salt,
            hash: self.derive(password, &salt, self.memory_kib, self.passes)?,
            memory_kib: self.memory_kib,
            passes: self.passes,
        })
    }

    /// Whether `password` is `stored`. With nothing stored it takes just as
    /// long, so time does not tell who exists.
    pub fn matches(&self, stored: Option<&StoredPassword>, password: &str) -> Result<bool> {
        let nobody = StoredPassword {
            salt: [0; 16],
            hash: [0; 32],
            memory_kib: self.memory_kib,
            passes: self.passes,
        };
        let against = stored.unwrap_or(&nobody);
        let derived = self.derive(password, &against.salt, against.memory_kib, against.passes)?;
        Ok(same(&derived, &against.hash) && stored.is_some())
    }

    fn derive(
        &self,
        password: &str,
        salt: &[u8; 16],
        memory: u32,
        passes: u32,
    ) -> Result<[u8; 32]> {
        let _turn = self.turn()?;
        // The same password typed on two keyboards may differ in bytes.
        let normal: String = password.nfkc().collect();
        phone_secret::hash(&normal, salt, memory, passes)
            .map(|hash| *hash)
            .map_err(Problem::Failed)
    }

    /// Waits for a turn to hash. It is over when the answer is dropped.
    fn turn(&self) -> Result<Turn<'_>> {
        let mut busy = self.busy.lock();
        let waited = self
            .free
            .wait_while_for(&mut busy, |busy| *busy >= AT_ONCE, PATIENCE);
        if waited.timed_out() && *busy >= AT_ONCE {
            return Err(Problem::plain("The server is busy. Try again in a moment."));
        }
        *busy += 1;
        Ok(Turn(self))
    }
}

struct Turn<'p>(&'p Passwords);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        *self.0.busy.lock() -= 1;
        self.0.free.notify_one();
    }
}

/// Compares without stopping at the first difference.
fn same(a: &[u8; 32], b: &[u8; 32]) -> bool {
    a.iter().zip(b).fold(0, |differ, (a, b)| differ | (a ^ b)) == 0
}

/// What is wrong with `password` as a new one, in plain words, or None.
pub fn problem(password: &str, nickname: &str) -> Option<String> {
    let length = password.chars().count();
    let mut different: Vec<char> = password.chars().collect();
    different.sort_unstable();
    different.dedup();
    let nameless = password
        .to_lowercase()
        .replace(&nickname.to_lowercase(), "");
    if length < MIN {
        Some(format!(
            "Use at least {MIN} characters. A few words in a row work well."
        ))
    } else if length > MAX {
        Some(format!("Use at most {MAX} characters."))
    } else if different.len() < 5 {
        Some("Use more different characters.".into())
    } else if nickname.chars().count() >= 3 && nameless.chars().count() < MIN / 2 {
        Some("Leave your name out of the password.".into())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_same_password_matches() {
        let passwords = Passwords::costing(64, 1);
        let stored = passwords.create("correct horse battery").unwrap();
        let matches = |typed: &str| passwords.matches(Some(&stored), typed).unwrap();
        assert!(matches("correct horse battery"));
        assert!(!matches("correct horse batterz"));
        assert!(!passwords.matches(None, "correct horse battery").unwrap());
        // é as one character, and as e with an accent.
        let accented = passwords.create("caf\u{e9} au lait 12").unwrap();
        assert!(
            passwords
                .matches(Some(&accented), "cafe\u{301} au lait 12")
                .unwrap()
        );
    }

    #[test]
    fn weak_passwords_are_named_as_such() {
        assert!(problem("short", "Dana").is_some());
        assert!(problem("aaaaaaaaaaaaaaaa", "Dana").is_some());
        assert!(problem("DanaDana1234", "Dana").is_some());
        assert!(problem(&"abcdefgh".repeat(30), "Dana").is_some());
        assert_eq!(problem("correct horse battery", "Dana"), None);
    }
}
