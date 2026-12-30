//! Showing that a browser holds the key it registers. The words name this
//! server and the account, and the prefix differs from the one over bundles,
//! so the proof is worth nothing anywhere else (assets/keys.js, `proveKey`).

use ed25519_dalek::{Signature, VerifyingKey};
use quitlock_core::circle::ServerAddress;

pub const PREFIX: &[u8] = b"QuitLock circle key v1\0";

pub fn words(server: &ServerAddress, account: &str) -> String {
    format!("{} {account}", server.name)
}

pub fn holds(server: &ServerAddress, account: &str, key: &[u8; 32], proof: &[u8; 64]) -> bool {
    let message = [PREFIX, words(server, account).as_bytes()].concat();
    VerifyingKey::from_bytes(key).is_ok_and(|key| {
        key.verify_strict(&message, &Signature::from_bytes(proof))
            .is_ok()
    })
}
