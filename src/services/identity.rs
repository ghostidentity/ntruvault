//! The keys of a vault: an NTRU+ key pair for encryption, and an ML-DSA key pair for
//! signatures.

use anyhow::Result;

use super::{kem, random::RandomSource, signature};
use crate::models::keys::{PublicKeys, SecretKeys};

pub fn generate(rng: &mut impl RandomSource) -> SecretKeys {
    SecretKeys {
        encryption: kem::generate_key(rng),
        signing: signature::generate_key(rng),
    }
}

pub fn public_keys(keys: &SecretKeys) -> Result<PublicKeys> {
    Ok(PublicKeys {
        encryption: kem::public_key(&keys.encryption)?,
        verification: signature::verification_key(&keys.signing),
    })
}
