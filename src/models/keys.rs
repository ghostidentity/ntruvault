use std::fmt;

use zeroize::Zeroizing;

use super::params::{
    CIPHERTEXT_BYTES, PUBLIC_KEY_BYTES, SECRET_KEY_BYTES, SHARED_KEY_BYTES, SIGNING_KEY_BYTES,
    VERIFICATION_KEY_BYTES,
};

#[derive(Debug)]
pub struct LengthError {
    kind: &'static str,
    expected: usize,
    actual: usize,
}

impl fmt::Display for LengthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            kind,
            expected,
            actual,
        } = self;
        write!(
            f,
            "not a valid {kind}: it has {actual} bytes instead of {expected}"
        )
    }
}

impl std::error::Error for LengthError {}

/// Defines a byte string of fixed length that is erased from memory after use.
macro_rules! sized_bytes {
    ($(#[$doc:meta])* $name:ident, $kind:literal, $size:expr) => {
        $(#[$doc])*
        pub struct $name(Zeroizing<Vec<u8>>);

        impl $name {
            pub fn from_bytes(bytes: Zeroizing<Vec<u8>>) -> Result<Self, LengthError> {
                if bytes.len() == $size {
                    Ok(Self(bytes))
                } else {
                    Err(LengthError { kind: $kind, expected: $size, actual: bytes.len() })
                }
            }

            pub fn as_bytes(&self) -> &[u8] {
                &self.0
            }
        }
    };
}

sized_bytes!(
    /// Packed polynomial `h = g / f`.
    PublicKey, "NTRU+ public key", PUBLIC_KEY_BYTES
);
sized_bytes!(
    /// Packed `f`, packed `1 / h`, then the hash of the public key.
    SecretKey, "NTRU+ secret key", SECRET_KEY_BYTES
);
sized_bytes!(
    /// Packed polynomial `c = h * r + m`.
    Ciphertext, "NTRU+ ciphertext", CIPHERTEXT_BYTES
);

sized_bytes!(
    /// Seed of an ML-DSA key pair.
    SigningKey, "ML-DSA signing key", SIGNING_KEY_BYTES
);
sized_bytes!(
    /// Public key of an ML-DSA key pair, which checks signatures.
    VerificationKey, "ML-DSA verification key", VERIFICATION_KEY_BYTES
);

/// The key that both sides end up with.
pub type SharedKey = Zeroizing<[u8; SHARED_KEY_BYTES]>;

/// The keys that encrypt the vault and check its signature.
pub struct PublicKeys {
    pub encryption: PublicKey,
    pub verification: VerificationKey,
}

/// The keys that decrypt and sign the vault.
pub struct SecretKeys {
    pub encryption: SecretKey,
    pub signing: SigningKey,
}
