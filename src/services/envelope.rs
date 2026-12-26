//! Signed encryption of the content of the vault.
//!
//! 1. NTRU+ creates a fresh random key, together with an encapsulated copy that only the
//!    secret key can open.
//! 2. AES-256-GCM encrypts the data with that key.
//! 3. ML-DSA signs the result.
//!
//! Opening an envelope is only possible in the opposite order: [`verify`] is the only way
//! to get a [`VerifiedEnvelope`], and only that can be decrypted.

use std::fmt;

use aes_gcm::{Aes256Gcm, KeyInit, Nonce, aead::AeadInOut};
use anyhow::{Result, anyhow, ensure};
use prost::Message;
use zeroize::Zeroizing;

use super::{
    hash::shake256,
    kem::{self, KemError},
    random::RandomSource,
    signature,
};
use crate::models::{
    keys::{Ciphertext, PublicKey, SecretKey, SigningKey, VerificationKey},
    proto,
};

const VERSION: u32 = 1;

/// Binds signatures and encrypted data to this program and purpose.
const CONTEXT: &[u8] = b"ntruplus vault";

#[derive(Debug, PartialEq, Eq)]
pub struct InvalidSignature;

impl fmt::Display for InvalidSignature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "the signature is not valid: the data was modified, or signed with another key. \
             Nothing was decrypted",
        )
    }
}

impl std::error::Error for InvalidSignature {}

pub fn seal(
    data: &[u8],
    recipient: &PublicKey,
    signer: &SigningKey,
    rng: &mut impl RandomSource,
) -> Result<proto::SignedEnvelope> {
    let (encapsulated_key, data_key) = kem::encapsulate(recipient, rng)?;
    let signer_key = signature::verification_key(signer);

    // The nonce can be constant, because every key encrypts only one message.
    let mut encrypted_data = data.to_vec();
    Aes256Gcm::new(&(*data_key).into())
        .encrypt_in_place(
            &Nonce::default(),
            &associated_data(&signer_key, &encapsulated_key),
            &mut encrypted_data,
        )
        .map_err(|_| anyhow!("the data is too large"))?;

    let envelope = proto::Envelope {
        version: VERSION,
        encapsulated_key: encapsulated_key.as_bytes().to_vec(),
        encrypted_data,
    }
    .encode_to_vec();
    let signature = signature::sign(signer, CONTEXT, &envelope, rng);
    Ok(proto::SignedEnvelope {
        envelope,
        signature,
    })
}

/// An envelope with a valid signature.
pub struct VerifiedEnvelope {
    encapsulated_key: Ciphertext,
    encrypted_data: Vec<u8>,
    associated_data: Vec<u8>,
}

/// Checks that `signer` signed this envelope.
pub fn verify(
    signed: &proto::SignedEnvelope,
    signer: &VerificationKey,
) -> Result<VerifiedEnvelope> {
    ensure!(
        signature::is_valid(signer, CONTEXT, &signed.envelope, &signed.signature),
        InvalidSignature
    );

    let envelope: proto::Envelope =
        proto::decode(&signed.envelope).ok_or_else(|| anyhow!("the envelope is malformed"))?;
    ensure!(
        envelope.version == VERSION,
        "this data needs a newer version of ntruplus"
    );
    let encapsulated_key = Ciphertext::from_bytes(envelope.encapsulated_key.into())?;
    Ok(VerifiedEnvelope {
        associated_data: associated_data(signer, &encapsulated_key),
        encapsulated_key,
        encrypted_data: envelope.encrypted_data,
    })
}

impl VerifiedEnvelope {
    pub fn decrypt(self, key: &SecretKey) -> Result<Zeroizing<Vec<u8>>> {
        let data_key = kem::decapsulate(key, &self.encapsulated_key)?;
        let mut data = Zeroizing::new(self.encrypted_data);
        Aes256Gcm::new(&(*data_key).into())
            .decrypt_in_place(&Nonce::default(), &self.associated_data, &mut *data)
            .map_err(|_| KemError::DecryptionFailed)?;
        Ok(data)
    }
}

/// The AES-GCM tag also covers who signed the data. Otherwise, somebody else could replace
/// the signature with their own, and pretend that the data came from them.
fn associated_data(signer: &VerificationKey, key: &Ciphertext) -> Vec<u8> {
    let signer_hash = shake256(&[signer.as_bytes()], 32);
    [CONTEXT, &signer_hash, key.as_bytes()].concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        models::keys::{PublicKeys, SecretKeys},
        services::{identity, random::OsRandom},
    };

    struct Person {
        secret: SecretKeys,
        public: PublicKeys,
    }

    fn person() -> Person {
        let secret = identity::generate(&mut OsRandom);
        let public = identity::public_keys(&secret).unwrap();
        Person { secret, public }
    }

    fn seal_for(data: &[u8], from: &Person, to: &Person) -> proto::SignedEnvelope {
        let (recipient, signer) = (&to.public.encryption, &from.secret.signing);
        seal(data, recipient, signer, &mut OsRandom).unwrap()
    }

    fn open_from(
        signed: &proto::SignedEnvelope,
        from: &Person,
        to: &Person,
    ) -> Result<Zeroizing<Vec<u8>>> {
        verify(signed, &from.public.verification)?.decrypt(&to.secret.encryption)
    }

    #[test]
    fn round_trips_any_length() {
        let (alice, bob) = (person(), person());
        for len in [0, 1, 32, 33, 1_000_000] {
            let data = vec![0xa5; len];
            let signed = seal_for(&data, &alice, &bob);
            assert_eq!(*open_from(&signed, &alice, &bob).unwrap(), data);
        }
    }

    #[test]
    fn same_data_encrypts_differently_each_time() {
        let me = person();
        let encrypt = || {
            let envelope = seal_for(b"hello", &me, &me).envelope;
            let envelope: proto::Envelope = proto::decode(&envelope).unwrap();
            envelope.encrypted_data
        };
        assert_ne!(encrypt(), encrypt());
    }

    #[test]
    fn rejects_other_signers_and_recipients() {
        let (alice, bob, eve) = (person(), person(), person());
        let signed = seal_for(b"hello", &alice, &bob);

        let error = open_from(&signed, &eve, &bob).err().unwrap();
        assert_eq!(error.downcast_ref(), Some(&InvalidSignature));
        assert!(open_from(&signed, &alice, &eve).is_err());
        assert!(open_from(&signed, &alice, &bob).is_ok());
    }

    #[test]
    fn others_cannot_claim_to_be_the_sender() {
        let (alice, bob, eve) = (person(), person(), person());
        let mut signed = seal_for(b"hello", &alice, &bob);
        signed.signature = signature::sign(
            &eve.secret.signing,
            CONTEXT,
            &signed.envelope,
            &mut OsRandom,
        );

        let verified = verify(&signed, &eve.public.verification).unwrap();
        assert!(verified.decrypt(&bob.secret.encryption).is_err());
    }

    #[test]
    fn rejects_every_modified_byte_and_truncation() {
        let me = person();
        let bytes = seal_for(b"hello", &me, &me).encode_to_vec();
        let open = |bytes: &[u8]| {
            let signed = proto::decode(bytes).ok_or_else(|| anyhow!("malformed"))?;
            open_from(&signed, &me, &me)
        };
        assert!(open(&bytes).is_ok());

        // Every byte near the start and the end, and some in between.
        let positions = (0..20).chain((20..bytes.len()).step_by(41));
        for i in positions.chain(bytes.len() - 5..bytes.len()) {
            let mut modified = bytes.clone();
            modified[i] ^= 1;
            assert!(open(&modified).is_err(), "byte {i}");
            assert!(open(&bytes[..i]).is_err(), "length {i}");
        }
        // Protobuf would ignore this unknown field.
        assert!(open(&[&bytes[..], &[0x18, 0x01]].concat()).is_err());
    }
}
