//! Sizes of the NTRU+1152 and ML-DSA-87 parameter sets, the strongest ones of both algorithms.

/// Number of coefficients in a polynomial.
pub const N: usize = 1152;

/// Size of a packed polynomial, at 12 bits per coefficient.
pub const POLY_BYTES: usize = N * 3 / 2;

/// Size of the public key hash that is stored in the secret key.
pub const HASH_BYTES: usize = 32;

pub const PUBLIC_KEY_BYTES: usize = POLY_BYTES;
pub const SECRET_KEY_BYTES: usize = 2 * POLY_BYTES + HASH_BYTES;
pub const CIPHERTEXT_BYTES: usize = POLY_BYTES;
pub const SHARED_KEY_BYTES: usize = 32;

/// Size of the seed that an ML-DSA key pair is derived from.
pub const SIGNING_KEY_BYTES: usize = 32;
pub const VERIFICATION_KEY_BYTES: usize = 2592;
