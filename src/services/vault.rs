//! The password vault.
//!
//! A vault has its own keys, protected by the master password, and entries that are encrypted
//! for and signed with these keys. The keys are in a separate key file. Without it, the vault
//! file does not even allow guessing the password.
//!
//! Vaults from version 0.2.0 have their keys in the vault file, until they get a key file.

use anyhow::{Context, Result, bail};
use prost::Message;
use zeroize::Zeroizing;

use super::{
    envelope::{self, InvalidSignature},
    identity, key_protection,
    random::RandomSource,
};
use crate::models::{
    keys::{PublicKeys, SecretKeys},
    proto::{self, Entry, KeyFile, ProtectedKeys, VaultFile},
};

pub struct OpenVault {
    keys: SecretKeys,
    public_keys: PublicKeys,
    protected_keys: ProtectedKeys,
    /// Whether the keys are in a key file instead of the vault file.
    has_key_file: bool,
    vault: proto::Vault,
}

/// Whether a vault file can only be opened together with its key file.
pub fn needs_key_file(bytes: &[u8]) -> bool {
    proto::decode::<VaultFile>(bytes)
        .is_some_and(|file| file.keys.is_none() && file.vault.is_some())
}

impl OpenVault {
    /// Creates an empty vault with new keys, which are in a key file.
    pub fn create(password: &str, rng: &mut impl RandomSource) -> Result<Self> {
        Self::with_new_keys(proto::Vault::default(), password, true, rng)
    }

    /// Creates a vault as version 0.2.0 did, with the keys in the vault file.
    #[cfg(test)]
    pub fn create_without_key_file(password: &str, rng: &mut impl RandomSource) -> Result<Self> {
        Self::with_new_keys(proto::Vault::default(), password, false, rng)
    }

    /// Opens a vault file. `key_file` is the content of its key file, if it needs one.
    pub fn open(bytes: &[u8], key_file: Option<&[u8]>, password: &str) -> Result<Self> {
        let file: VaultFile = proto::decode(bytes).context("this is not a vault file")?;
        let signed = file.vault.context("the vault file is incomplete")?;
        let has_key_file = file.keys.is_none();
        let protected_keys = match (file.keys, key_file) {
            (Some(keys), _) => keys,
            (None, Some(bytes)) => proto::decode::<KeyFile>(bytes)
                .and_then(|file| file.keys)
                .context("this is not a key file")?,
            (None, None) => bail!("this vault needs its key file"),
        };

        let keys = key_protection::unlock(&protected_keys, password)?;
        let public_keys = identity::public_keys(&keys)?;
        // The verification key is trustworthy, because it was protected by the password.
        let verified = match envelope::verify(&signed, &public_keys.verification) {
            Err(error) if has_key_file && error.is::<InvalidSignature>() => {
                return Err(error.context("this may be the key file of another vault"));
            }
            result => result?,
        };
        let bytes = verified.decrypt(&keys.encryption)?;
        let vault = proto::decode(&bytes).context("the content of the vault is malformed")?;
        Ok(Self {
            keys,
            public_keys,
            protected_keys,
            has_key_file,
            vault,
        })
    }

    /// Encrypts and signs the vault. The result is the new content of the vault file.
    pub fn to_bytes(&self, rng: &mut impl RandomSource) -> Result<Vec<u8>> {
        let data = Zeroizing::new(self.vault.encode_to_vec());
        let signed = envelope::seal(&data, &self.public_keys.encryption, &self.keys.signing, rng)?;
        let file = VaultFile {
            keys: (!self.has_key_file).then(|| self.protected_keys.clone()),
            vault: Some(signed),
        };
        Ok(file.encode_to_vec())
    }

    /// The content of the key file, if the vault has one.
    pub fn key_file(&self) -> Option<Vec<u8>> {
        let keys = Some(self.protected_keys.clone());
        self.has_key_file.then(|| KeyFile { keys }.encode_to_vec())
    }

    /// Returns this vault with a new password and new keys. With the old keys, old copies of
    /// the files and the old password would be enough to read later versions.
    pub fn with_password(&self, password: &str, rng: &mut impl RandomSource) -> Result<Self> {
        Self::with_new_keys(self.vault.clone(), password, self.has_key_file, rng)
    }

    /// Returns this vault with new keys that are in a key file. The old keys are not enough,
    /// because older copies of the vault file still contain them.
    pub fn with_key_file(&self, password: &str, rng: &mut impl RandomSource) -> Result<Self> {
        Self::with_new_keys(self.vault.clone(), password, true, rng)
    }

    pub fn has_password(&self, password: &str) -> bool {
        key_protection::unlock(&self.protected_keys, password).is_ok()
    }

    pub fn entries(&self) -> &[Entry] {
        &self.vault.entries
    }

    pub fn entries_mut(&mut self) -> &mut Vec<Entry> {
        &mut self.vault.entries
    }

    fn with_new_keys(
        vault: proto::Vault,
        password: &str,
        has_key_file: bool,
        rng: &mut impl RandomSource,
    ) -> Result<Self> {
        key_protection::check_new_password(password)?;
        let keys = identity::generate(rng);
        Ok(Self {
            public_keys: identity::public_keys(&keys)?,
            protected_keys: key_protection::protect(&keys, password, rng)?,
            keys,
            has_key_file,
            vault,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::{
        envelope::InvalidSignature,
        hash::shake256,
        random::{FixedRandom, OsRandom},
    };

    fn vault(password: &str) -> OpenVault {
        vault_with(password, &mut OsRandom)
    }

    fn vault_with(password: &str, rng: &mut impl RandomSource) -> OpenVault {
        let mut vault = OpenVault::create_without_key_file(password, rng).unwrap();
        vault.entries_mut().push(Entry {
            title: "Mail".into(),
            username: "someone".into(),
            password: "pässword 안녕".into(),
            website: "https://example.com".into(),
            notes: "two\nlines".into(),
        });
        vault
    }

    /// If this fails, existing vaults can no longer be opened.
    #[test]
    fn format_is_unchanged() {
        let rng = &mut FixedRandom(0);
        let bytes = vault_with("correct horse", rng).to_bytes(rng).unwrap();
        assert_eq!(
            hex::encode(&*shake256(&[&bytes], 32)),
            "e774dbff6720eb06862edcda2a48c347532f0b34bc937703c339a32999a216ce"
        );
    }

    #[test]
    fn opens_only_with_the_right_password() {
        let vault = vault("correct horse");
        let bytes = vault.to_bytes(&mut OsRandom).unwrap();
        let opened = OpenVault::open(&bytes, None, "correct horse").unwrap();
        assert_eq!(opened.entries(), vault.entries());
        assert!(OpenVault::open(&bytes, None, "wrong horse").is_err());
        assert!(OpenVault::create("short", &mut OsRandom).is_err());
    }

    #[test]
    fn file_does_not_contain_readable_entries() {
        let bytes = vault("correct horse").to_bytes(&mut OsRandom).unwrap();
        for text in ["Mail", "someone", "example", "lines"] {
            assert!(!bytes.windows(text.len()).any(|w| w == text.as_bytes()));
        }
    }

    #[test]
    fn rejects_entries_signed_with_other_keys() {
        let decode = |vault: &OpenVault| -> VaultFile {
            proto::decode(&vault.to_bytes(&mut OsRandom).unwrap()).unwrap()
        };
        let mut file = decode(&vault("correct horse"));
        file.vault = decode(&vault("correct horse")).vault;

        let error = OpenVault::open(&file.encode_to_vec(), None, "correct horse");
        assert_eq!(error.err().unwrap().downcast_ref(), Some(&InvalidSignature));
    }

    #[test]
    fn new_password_replaces_the_keys() {
        let old = vault("correct horse");
        let new = old.with_password("battery staple", &mut OsRandom).unwrap();
        assert!(new.has_password("battery staple") && !new.has_password("correct horse"));
        assert_ne!(new.keys.signing.as_bytes(), old.keys.signing.as_bytes());

        let bytes = new.to_bytes(&mut OsRandom).unwrap();
        assert!(OpenVault::open(&bytes, None, "correct horse").is_err());
        let opened = OpenVault::open(&bytes, None, "battery staple").unwrap();
        assert_eq!(opened.entries(), old.entries());
    }

    #[test]
    fn key_file_is_needed() {
        let vault = vault("correct horse");
        assert!(vault.key_file().is_none());
        let vault = vault.with_key_file("correct horse", &mut OsRandom).unwrap();
        let (bytes, key) = (
            vault.to_bytes(&mut OsRandom).unwrap(),
            vault.key_file().unwrap(),
        );
        assert!(needs_key_file(&bytes));

        let opened = OpenVault::open(&bytes, Some(&key), "correct horse").unwrap();
        assert_eq!(opened.entries(), vault.entries());
        assert_eq!(opened.key_file().unwrap(), key);
        assert!(OpenVault::open(&bytes, Some(&key), "wrong horse").is_err());
        assert!(OpenVault::open(&bytes, None, "correct horse").is_err());
        assert!(OpenVault::open(&bytes, Some(&bytes), "correct horse").is_err());
        assert!(OpenVault::open(&bytes, Some(b""), "correct horse").is_err());
    }

    #[test]
    fn vault_file_does_not_contain_the_keys_of_the_key_file() {
        let vault = OpenVault::create("correct horse", &mut OsRandom).unwrap();
        let bytes = vault.to_bytes(&mut OsRandom).unwrap();
        let keys = &vault.protected_keys;
        for part in [&keys.salt[..], &keys.encrypted_keys[..16]] {
            assert!(!bytes.windows(part.len()).any(|w| w == part));
        }
    }

    #[test]
    fn rejects_key_files_of_other_vaults() {
        let create = || OpenVault::create("correct horse", &mut OsRandom).unwrap();
        let bytes = create().to_bytes(&mut OsRandom).unwrap();
        let other = create().key_file().unwrap();
        let error = OpenVault::open(&bytes, Some(&other), "correct horse");
        assert_eq!(error.err().unwrap().downcast_ref(), Some(&InvalidSignature));
    }

    /// If this fails, existing key files can no longer be used.
    #[test]
    fn key_file_format_is_unchanged() {
        let rng = &mut FixedRandom(0);
        let vault = OpenVault::create("correct horse", rng).unwrap();
        let files = [vault.key_file().unwrap(), vault.to_bytes(rng).unwrap()].concat();
        assert_eq!(
            hex::encode(&*shake256(&[&files], 32)),
            "a23992c7f5c0c41f07a070d835ec3c491a764f8aef354c887a3c9764d2d9ddcf"
        );
    }
}
