//! Password protection for secret keys.
//!
//! Argon2id turns the password into a key, and AES-256-GCM encrypts the secret keys with it.

use std::fmt;

use aes_gcm::{Aes256Gcm, KeyInit, Nonce, aead::AeadInOut};
use anyhow::{Context, Result, anyhow, ensure};
use argon2::{Algorithm, Argon2, Params, Version};
use prost::Message;
use zeroize::Zeroizing;

use super::random::RandomSource;
use crate::models::{
    keys::{SecretKey, SecretKeys, SigningKey},
    proto,
};

/// The fewest characters that a new password can have.
pub const MIN_PASSWORD_CHARS: usize = 8;

const VERSION: u32 = 1;
const CONTEXT: &[u8] = b"ntruplus secret keys";
const SALT_BYTES: usize = 16;

// The cost of one password guess. These values belong to `VERSION`: changing them requires
// a new version, or existing keys can no longer be unlocked.
const MEMORY_KIB: u32 = 256 * 1024;
const PASSES: u32 = 3;
const LANES: u32 = 1;

#[derive(Debug, PartialEq, Eq)]
pub struct UnlockError;

impl fmt::Display for UnlockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("wrong password, or the file was modified")
    }
}

impl std::error::Error for UnlockError {}

pub fn check_new_password(password: &str) -> Result<()> {
    ensure!(
        password.chars().count() >= MIN_PASSWORD_CHARS,
        "the password needs at least {MIN_PASSWORD_CHARS} characters"
    );
    Ok(())
}

pub fn protect(
    keys: &SecretKeys,
    password: &str,
    rng: &mut impl RandomSource,
) -> Result<proto::ProtectedKeys> {
    let mut salt = vec![0; SALT_BYTES];
    rng.fill(&mut salt);

    let mut encrypted_keys = proto::SecretKeys {
        encryption_key: keys.encryption.as_bytes().to_vec(),
        signing_key: keys.signing.as_bytes().to_vec(),
    }
    .encode_to_vec();
    // Encrypting in place leaves no copy of the secret keys behind. The nonce can be
    // constant, because every salt leads to a different key.
    cipher(password, &salt)?
        .encrypt_in_place(&Nonce::default(), CONTEXT, &mut encrypted_keys)
        .map_err(|_| anyhow!("cannot encrypt the secret keys"))?;
    Ok(proto::ProtectedKeys {
        version: VERSION,
        salt,
        encrypted_keys,
    })
}

pub fn unlock(protected: &proto::ProtectedKeys, password: &str) -> Result<SecretKeys> {
    ensure!(
        protected.version == VERSION,
        "this file needs a newer version of ntruplus"
    );
    let mut bytes = Zeroizing::new(protected.encrypted_keys.clone());
    cipher(password, &protected.salt)?
        .decrypt_in_place(&Nonce::default(), CONTEXT, &mut *bytes)
        .map_err(|_| UnlockError)?;

    let keys: proto::SecretKeys = proto::decode(&bytes).context("the secret keys are malformed")?;
    Ok(SecretKeys {
        encryption: SecretKey::from_bytes(keys.encryption_key.clone().into())?,
        signing: SigningKey::from_bytes(keys.signing_key.clone().into())?,
    })
}

/// Derives the encryption key from the password. This is slow on purpose.
fn cipher(password: &str, salt: &[u8]) -> Result<Aes256Gcm> {
    let mut key = Zeroizing::new([0; 32]);
    Params::new(MEMORY_KIB, PASSES, LANES, Some(key.len()))
        .and_then(|params| {
            Argon2::new(Algorithm::Argon2id, Version::V0x13, params).hash_password_into(
                password.as_bytes(),
                salt,
                &mut *key,
            )
        })
        .map_err(|error| anyhow!("cannot process the password: {error}"))?;
    Ok(Aes256Gcm::new(&(*key).into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::{
        hash::shake256,
        identity,
        random::{FixedRandom, OsRandom},
    };

    /// If this fails, existing keys and vaults can no longer be unlocked.
    #[test]
    fn format_is_unchanged() {
        let rng = &mut FixedRandom(0);
        let protected = protect(&identity::generate(rng), "correct horse", rng).unwrap();
        let hash = shake256(&[&protected.encode_to_vec()], 32);
        assert_eq!(
            hex::encode(&*hash),
            "20b776ff537aee5e1123aa221cf80202e830603001e4622cc4757ce77a3294a6"
        );
    }

    #[test]
    fn unlocks_only_with_the_right_password() {
        let keys = identity::generate(&mut OsRandom);
        let protected = protect(&keys, "correct horse", &mut OsRandom).unwrap();

        let unlocked = unlock(&protected, "correct horse").unwrap();
        assert_eq!(unlocked.encryption.as_bytes(), keys.encryption.as_bytes());
        assert_eq!(unlocked.signing.as_bytes(), keys.signing.as_bytes());
        for wrong in ["", "Correct horse", "correct horse "] {
            assert!(unlock(&protected, wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn rejects_modified_keys() {
        let keys = identity::generate(&mut OsRandom);
        let protected = protect(&keys, "correct horse", &mut OsRandom).unwrap();

        let mut other_salt = protected.clone();
        other_salt.salt[0] ^= 1;
        let mut other_key = protected.clone();
        other_key.encrypted_keys[0] ^= 1;
        let mut other_tag = protected.clone();
        *other_tag.encrypted_keys.last_mut().unwrap() ^= 1;
        let mut truncated = protected;
        truncated.encrypted_keys.pop();
        for modified in [other_salt, other_key, other_tag, truncated] {
            assert!(unlock(&modified, "correct horse").is_err());
        }
    }
}
