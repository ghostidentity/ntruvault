//! The NTRU+ key encapsulation mechanism, with the parameter set NTRU+1152.
//!
//! This is a port of the reference code of the final KpqC version, from
//! <https://github.com/ntruplus/ntruplus> at commit 0c64867. Its license is in
//! `LICENSE-NTRUPLUS`. The port has not been audited or hardened against side channels.

use std::fmt;

use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use super::{
    hash::{hash_f, hash_g, hash_h, shake256},
    poly::{BLOCK_BYTES, Poly, SAMPLE_BYTES},
    random::RandomSource,
};
use crate::models::{
    keys::{Ciphertext, PublicKey, SecretKey, SharedKey},
    params::{POLY_BYTES, SECRET_KEY_BYTES},
};

#[derive(Debug, PartialEq, Eq)]
pub enum KemError {
    MalformedKey,
    DecryptionFailed,
}

impl fmt::Display for KemError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::MalformedKey => "the key is malformed",
            Self::DecryptionFailed => {
                "decryption failed: wrong key, or the encrypted data was modified"
            }
        })
    }
}

impl std::error::Error for KemError {}

pub fn generate_key(rng: &mut impl RandomSource) -> SecretKey {
    let mut sample = || {
        let mut seed = Zeroizing::new([0; 32]);
        rng.fill(&mut *seed);
        Poly::sample(&shake256(&[&*seed], SAMPLE_BYTES)).triple()
    };

    let (f, f_inv) = loop {
        let f = sample().add_one().ntt();
        if let Some(f_inv) = f.invert() {
            break (f, f_inv);
        }
    };
    let (g, g_inv) = loop {
        let g = sample().ntt();
        if let Some(g_inv) = g.invert() {
            break (g, g_inv);
        }
    };

    let public = g.mul(&f_inv).to_bytes();
    let mut secret = Zeroizing::new(Vec::with_capacity(SECRET_KEY_BYTES));
    secret.extend_from_slice(&f.to_bytes());
    secret.extend_from_slice(&f.mul(&g_inv).to_bytes());
    secret.extend_from_slice(&hash_f(&public));

    SecretKey::from_bytes(secret).expect("the three parts form a secret key")
}

/// Creates a random shared key, and a ciphertext from which only the owner of the
/// secret key can recover it.
pub fn encapsulate(
    key: &PublicKey,
    rng: &mut impl RandomSource,
) -> Result<(Ciphertext, SharedKey), KemError> {
    let h = Poly::from_bytes(key.as_bytes()).ok_or(KemError::MalformedKey)?;
    let mut block = Zeroizing::new([0; BLOCK_BYTES]);
    rng.fill(&mut *block);

    let (shared_key, r) = derive(&*block, &hash_f(key.as_bytes()));
    let m = Poly::encode(&*block, &hash_g(&r.to_bytes())).ntt();
    let c = h.mul(&r).add(&m);

    let ciphertext =
        Ciphertext::from_bytes(c.to_bytes()).expect("a packed polynomial is a ciphertext");
    Ok((ciphertext, shared_key))
}

/// Recovers the shared key from a ciphertext.
pub fn decapsulate(key: &SecretKey, ciphertext: &Ciphertext) -> Result<SharedKey, KemError> {
    let (f, rest) = key.as_bytes().split_at(POLY_BYTES);
    let (h_inv, public_key_hash) = rest.split_at(POLY_BYTES);
    let f = Poly::from_bytes(f).ok_or(KemError::MalformedKey)?;
    let h_inv = Poly::from_bytes(h_inv).ok_or(KemError::MalformedKey)?;
    let c = Poly::from_bytes(ciphertext.as_bytes()).ok_or(KemError::DecryptionFailed)?;

    // Recover m from c * f, then r = (c - m) / h.
    let m = c.mul(&f).inverse_ntt().centered_mod3();
    let r = c.sub(&m.clone().ntt()).mul(&h_inv).to_bytes();
    let (block, valid_encoding) = m.decode(&hash_g(&r));

    // An honest sender derived r from the block, so any change to c shows up here.
    let (shared_key, expected_r) = derive(&block, public_key_hash);
    if bool::from(valid_encoding & r.ct_eq(&expected_r.to_bytes())) {
        Ok(shared_key)
    } else {
        Err(KemError::DecryptionFailed)
    }
}

/// Recalculates the public key that belongs to a secret key.
pub fn public_key(key: &SecretKey) -> Result<PublicKey, KemError> {
    let (h_inv, public_key_hash) = key.as_bytes()[POLY_BYTES..].split_at(POLY_BYTES);
    let public = Poly::from_bytes(h_inv)
        .and_then(|h_inv| h_inv.invert())
        .ok_or(KemError::MalformedKey)?
        .to_bytes();
    if *hash_f(&public) != *public_key_hash {
        return Err(KemError::MalformedKey);
    }
    Ok(PublicKey::from_bytes(public).expect("a packed polynomial is a public key"))
}

/// Derives the shared key and the encryption randomness `r`, which is in the NTT domain.
fn derive(block: &[u8], public_key_hash: &[u8]) -> (SharedKey, Poly) {
    let mut shared_key = SharedKey::default();
    let output = hash_h(block, public_key_hash);
    let (key_part, r_part) = output.split_at(shared_key.len());
    shared_key.copy_from_slice(key_part);
    (shared_key, Poly::sample(r_part).ntt())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::random::{FixedRandom, OsRandom};

    struct KeyPair {
        public: PublicKey,
        secret: SecretKey,
    }

    fn generate_keypair(rng: &mut impl RandomSource) -> KeyPair {
        let secret = generate_key(rng);
        let public = public_key(&secret).unwrap();
        KeyPair { public, secret }
    }

    /// Encapsulation and decapsulation can agree with each other and still both be wrong.
    /// This hash was recorded when the code reproduced all 100 official NTRU+1152 vectors.
    #[test]
    fn output_matches_verified_version() {
        let rng = &mut FixedRandom(0);
        let mut outputs = Vec::new();
        for _ in 0..20 {
            let keys = generate_keypair(rng);
            let (ciphertext, shared_key) = encapsulate(&keys.public, rng).unwrap();
            outputs.extend_from_slice(keys.public.as_bytes());
            outputs.extend_from_slice(keys.secret.as_bytes());
            outputs.extend_from_slice(ciphertext.as_bytes());
            outputs.extend_from_slice(&*shared_key);
        }
        assert_eq!(
            hex::encode(&*shake256(&[&outputs], 32)),
            "cf8a50abb3da0c151ac443409708b07d95af5388f897e74a48fa589a467cd9ab"
        );
    }

    #[test]
    fn both_sides_get_the_same_key() {
        for _ in 0..50 {
            let keys = generate_keypair(&mut OsRandom);
            let (ciphertext, shared_key) = encapsulate(&keys.public, &mut OsRandom).unwrap();
            assert_eq!(decapsulate(&keys.secret, &ciphertext), Ok(shared_key));
        }
    }

    #[test]
    fn rejects_wrong_key() {
        let keys = generate_keypair(&mut OsRandom);
        let other = generate_keypair(&mut OsRandom);
        let (ciphertext, _) = encapsulate(&keys.public, &mut OsRandom).unwrap();
        assert_eq!(
            decapsulate(&other.secret, &ciphertext),
            Err(KemError::DecryptionFailed)
        );
    }

    #[test]
    fn rejects_modified_ciphertext() {
        let keys = generate_keypair(&mut OsRandom);
        let (ciphertext, _) = encapsulate(&keys.public, &mut OsRandom).unwrap();
        for i in (0..ciphertext.as_bytes().len()).step_by(17) {
            let mut bytes = Zeroizing::new(ciphertext.as_bytes().to_vec());
            bytes[i] ^= 1 << (i % 8);
            let modified = Ciphertext::from_bytes(bytes).unwrap();
            assert_eq!(
                decapsulate(&keys.secret, &modified),
                Err(KemError::DecryptionFailed)
            );
        }
    }

    /// Adding q to a coefficient encodes the same polynomial with different bytes.
    #[test]
    fn rejects_second_encoding_of_same_ciphertext() {
        const Q: u16 = 3457;
        let keys = generate_keypair(&mut OsRandom);

        // The first two bytes hold coefficient 0. It must stay below 2^12 with q added.
        let (mut bytes, coeff) = loop {
            let (ciphertext, _) = encapsulate(&keys.public, &mut OsRandom).unwrap();
            let bytes = Zeroizing::new(ciphertext.as_bytes().to_vec());
            let coeff = u16::from_le_bytes([bytes[0], bytes[1] & 0xf]);
            if coeff + Q < 1 << 12 {
                break (bytes, coeff);
            }
        };
        let [low, high] = (coeff + Q).to_le_bytes();
        bytes[0] = low;
        bytes[1] = bytes[1] & 0xf0 | high;

        let modified = Ciphertext::from_bytes(bytes).unwrap();
        assert_eq!(
            decapsulate(&keys.secret, &modified),
            Err(KemError::DecryptionFailed)
        );
    }

    #[test]
    fn rejects_damaged_secret_key() {
        let key = generate_key(&mut OsRandom);
        let mut damaged = Zeroizing::new(key.as_bytes().to_vec());
        *damaged.last_mut().unwrap() ^= 1;
        let damaged = SecretKey::from_bytes(damaged).unwrap();
        assert_eq!(public_key(&damaged).err(), Some(KemError::MalformedKey));
    }

    #[test]
    fn rejects_malformed_public_key() {
        let key = PublicKey::from_bytes(vec![0xff; POLY_BYTES].into()).unwrap();
        assert_eq!(
            encapsulate(&key, &mut OsRandom).err(),
            Some(KemError::MalformedKey)
        );
    }
}
