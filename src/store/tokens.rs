//! Secrets the server gives out: in cookies, links and one-time codes. Only
//! their hashes are stored.

use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

/// No 0, O, 1 or I, which people mix up.
const ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

/// 256 random bits, for a cookie or a link.
pub fn token() -> String {
    BASE64_URL_SAFE_NO_PAD.encode(random::<32>())
}

/// A code to type by hand, such as `K7QM-2XHD`: 40 random bits, for an hour,
/// with slowed-down guessing.
pub fn code() -> String {
    let letters: String = random::<8>()
        .iter()
        .map(|byte| ALPHABET[usize::from(byte & 31)] as char)
        .collect();
    format!("{}-{}", &letters[..4], &letters[4..])
}

/// An ID that says nothing about what it names.
pub fn id() -> String {
    hex::encode(random::<10>())
}

/// A system without random numbers can keep nothing secret, so there is
/// nothing better to do than to stop.
pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the system has no random numbers");
    bytes
}

pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub fn hash(token: &str) -> [u8; 32] {
    sha256(token.as_bytes())
}

/// A code as stored, whatever case or spacing it was typed in.
pub fn hash_code(typed: &str) -> [u8; 32] {
    let letters: String = typed
        .to_uppercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    hash(&letters)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_the_same_however_it_is_typed() {
        let code = code();
        assert_eq!(code.len(), 9);
        let typed = code.to_lowercase().replace('-', " ");
        assert_eq!(hash_code(&code), hash_code(&typed));
        assert_ne!(hash_code(&code), hash_code("AAAA-AAAA"));
    }

    #[test]
    fn tokens_fit_in_a_link_and_a_cookie() {
        let token = token();
        assert_eq!(token.len(), 43);
        assert!(
            token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        );
    }
}
