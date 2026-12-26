//! The hash functions F, G and H of NTRU+, separated by their first input byte.

use shake::{
    Shake256,
    digest::{ExtendableOutput, Update, XofReader},
};
use zeroize::Zeroizing;

use super::poly::SAMPLE_BYTES;
use crate::models::params::{HASH_BYTES, SHARED_KEY_BYTES};

pub fn shake256(parts: &[&[u8]], out_len: usize) -> Zeroizing<Vec<u8>> {
    let mut hasher = Shake256::default();
    for part in parts {
        hasher.update(part);
    }
    let mut out = Zeroizing::new(vec![0; out_len]);
    hasher.finalize_xof().read(&mut out);
    out
}

/// F: hashes the public key.
pub fn hash_f(public_key: &[u8]) -> Zeroizing<Vec<u8>> {
    shake256(&[&[0x00], public_key], HASH_BYTES)
}

/// G: derives the mask that hides the message block.
pub fn hash_g(packed_r: &[u8]) -> Zeroizing<Vec<u8>> {
    shake256(&[&[0x01], packed_r], SAMPLE_BYTES)
}

/// H: derives the shared key, followed by the bytes that `r` is sampled from.
pub fn hash_h(block: &[u8], public_key_hash: &[u8]) -> Zeroizing<Vec<u8>> {
    shake256(
        &[&[0x02], block, public_key_hash],
        SHARED_KEY_BYTES + SAMPLE_BYTES,
    )
}
