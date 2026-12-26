//! Signatures with ML-DSA-87 (FIPS 204), the strongest parameter set of ML-DSA.
//!
//! Every signature has a context, so that a signature for one purpose is not valid for
//! another one.

use ml_dsa::{MlDsa87, Signature};
use zeroize::Zeroizing;

use super::random::RandomSource;
use crate::models::keys::{SigningKey, VerificationKey};

pub fn generate_key(rng: &mut impl RandomSource) -> SigningKey {
    let mut seed = Zeroizing::new(vec![0; 32]);
    rng.fill(&mut seed);
    SigningKey::from_bytes(seed).expect("the seed has the right length")
}

/// The key that others need to check signatures made with `key`.
pub fn verification_key(key: &SigningKey) -> VerificationKey {
    let bytes = expand(key).expanded_key().verifying_key().encode();
    VerificationKey::from_bytes(bytes.to_vec().into()).expect("ML-DSA-87 keys have a fixed length")
}

pub fn sign(
    key: &SigningKey,
    context: &[u8],
    message: &[u8],
    rng: &mut impl RandomSource,
) -> Vec<u8> {
    let mut random = ml_dsa::B32::default();
    rng.fill(&mut random);

    // The start of the signed data according to FIPS 204, algorithm 2.
    let context_len = u8::try_from(context.len()).expect("contexts are short constants");
    let prefix = [0, context_len];
    let signature = expand(key)
        .expanded_key()
        .sign_internal(&[&prefix, context, message], &random);
    signature.encode().to_vec()
}

pub fn is_valid(key: &VerificationKey, context: &[u8], message: &[u8], signature: &[u8]) -> bool {
    let key = key.as_bytes().try_into().expect("the length was checked");
    let key = ml_dsa::VerifyingKey::<MlDsa87>::decode(&key);
    Signature::<MlDsa87>::try_from(signature)
        .is_ok_and(|signature| key.verify_with_context(message, context, &signature))
}

fn expand(key: &SigningKey) -> ml_dsa::SigningKey<MlDsa87> {
    let seed = key.as_bytes().try_into().expect("the length was checked");
    ml_dsa::SigningKey::from_seed(&seed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::random::OsRandom;

    #[test]
    fn accepts_only_the_signed_message() {
        let key = generate_key(&mut OsRandom);
        let public = verification_key(&key);
        let signature = sign(&key, b"context", b"message", &mut OsRandom);
        assert!(is_valid(&public, b"context", b"message", &signature));

        assert!(!is_valid(&public, b"context", b"messagE", &signature));
        assert!(!is_valid(&public, b"contexT", b"message", &signature));
        assert!(!is_valid(&public, b"contextm", b"essage", &signature));
        let other = verification_key(&generate_key(&mut OsRandom));
        assert!(!is_valid(&other, b"context", b"message", &signature));
    }

    #[test]
    fn rejects_modified_signatures() {
        let key = generate_key(&mut OsRandom);
        let public = verification_key(&key);
        let signature = sign(&key, b"", b"message", &mut OsRandom);
        for i in (0..signature.len()).step_by(97) {
            let mut modified = signature.clone();
            modified[i] ^= 1;
            assert!(!is_valid(&public, b"", b"message", &modified), "byte {i}");
        }
        assert!(!is_valid(&public, b"", b"message", b""));
        assert!(!is_valid(&public, b"", b"message", &signature[1..]));
    }
}
