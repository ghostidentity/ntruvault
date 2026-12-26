//! The state of the program, independent of its window.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use crate::{
    models::proto::Entry,
    repositories::stored_file::StoredFile,
    services::{
        random::OsRandom,
        vault::{OpenVault, needs_key_file},
    },
};
use anyhow::{Context, Result, ensure};

pub struct App {
    path: PathBuf,
    /// `None` while the vault is locked, or while its password is being changed.
    pub session: Option<Session>,
    last_activity: Instant,
}

/// An unlocked vault.
pub struct Session {
    vault: OpenVault,
    file: StoredFile,
    /// `None` for vaults from version 0.2.0, until they get a key file.
    key_file: Option<StoredFile>,
}

impl App {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            session: None,
            last_activity: Instant::now(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether the vault can only be unlocked with a key file.
    pub fn needs_key_file(&self) -> bool {
        StoredFile::load(&self.path).is_ok_and(|file| needs_key_file(file.content()))
    }

    pub fn note_activity(&mut self) {
        self.last_activity = Instant::now();
    }

    pub fn is_inactive_for(&self, time: Duration) -> bool {
        self.session.is_some() && self.last_activity.elapsed() >= time
    }

    pub fn entries(&self) -> &[Entry] {
        self.session
            .as_ref()
            .map_or(&[], |session| session.vault.entries())
    }

    /// Finds the entries that contain all words of `text`, sorted by title. The password
    /// and the notes are not searched.
    pub fn search(&self, text: &str) -> Vec<(usize, &Entry)> {
        let text = text.to_lowercase();
        let mut found: Vec<_> = self
            .entries()
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                let fields = [&entry.title, &entry.username, &entry.website];
                let fields = fields.map(|field| field.to_lowercase());
                text.split_whitespace()
                    .all(|word| fields.iter().any(|field| field.contains(word)))
            })
            .collect();
        found.sort_by_cached_key(|(_, entry)| entry.title.to_lowercase());
        found
    }

    /// Changes the entries and saves the vault. If that fails, nothing changes.
    pub fn change_entries(&mut self, change: impl FnOnce(&mut Vec<Entry>)) -> Result<()> {
        let session = self.session.as_mut().context("the vault is locked")?;
        let previous = session.vault.entries().to_vec();
        change(session.vault.entries_mut());
        session.save().inspect_err(|_| {
            *session.vault.entries_mut() = previous;
        })
    }
}

impl Session {
    /// Creates a vault and its key file.
    pub fn create(path: &Path, key_path: &Path, password: &str) -> Result<Self> {
        let vault = OpenVault::create(password, &mut OsRandom)?;
        let content = vault.to_bytes(&mut OsRandom)?;
        let key_file = create_key_file(key_path, &vault)?;
        match StoredFile::create(path, content) {
            Ok(file) => Ok(Self {
                vault,
                file,
                key_file: Some(key_file),
            }),
            Err(error) => {
                key_file.delete();
                Err(error)
            }
        }
    }

    pub fn unlock(path: &Path, key_path: Option<&Path>, password: &str) -> Result<Self> {
        let file = StoredFile::load(path)?;
        if !needs_key_file(file.content()) {
            let vault = OpenVault::open(file.content(), None, password)?;
            return Ok(Self {
                vault,
                file,
                key_file: None,
            });
        }

        let key_path = key_path.context("choose the key file of this vault first")?;
        let open =
            |key: &StoredFile| OpenVault::open(file.content(), Some(key.content()), password);
        let opened = StoredFile::load(key_path).and_then(|key| Ok((open(&key)?, key)));
        let (vault, key_file) = match opened {
            Ok(opened) => opened,
            // If the program was stopped while it changed the password, the vault may already
            // have the keys that did not replace the key file yet.
            Err(error) => {
                let prepared = StoredFile::load_prepared(key_path);
                let opened = prepared.and_then(|key| Some((open(&key).ok()?, key)));
                let (vault, mut key_file) = opened.ok_or(error)?;
                // If this fails, it is repeated before the next change.
                let _ = key_file.finish();
                (vault, key_file)
            }
        };
        Ok(Self {
            vault,
            file,
            key_file: Some(key_file),
        })
    }

    pub fn change_password(&mut self, current: &str, password: &str) -> Result<()> {
        self.check_password(current)?;
        let vault = self.vault.with_password(password, &mut OsRandom)?;
        let content = vault.to_bytes(&mut OsRandom)?;

        // Both files have to change. At any moment, there is a key file on disk that fits the
        // vault file: the old one, or the prepared one.
        if let Some((key_file, keys)) = self.key_file.as_mut().zip(vault.key_file()) {
            key_file.prepare(keys)?;
        }
        if let Err(error) = self.file.save(content) {
            if let Some(key_file) = &mut self.key_file {
                key_file.cancel();
            }
            return Err(error);
        }
        self.vault = vault;
        if let Some(key_file) = &mut self.key_file {
            key_file.finish().context(
                "the password was changed, but the key file could not be replaced. Unlock the \
                 vault with the new password to try again",
            )?;
        }
        Ok(())
    }

    /// Moves the keys out of the vault file, into a new key file.
    pub fn add_key_file(&mut self, password: &str, key_path: &Path) -> Result<()> {
        ensure!(self.key_file.is_none(), "this vault already has a key file");
        self.check_password(password)?;
        let vault = self.vault.with_key_file(password, &mut OsRandom)?;
        let content = vault.to_bytes(&mut OsRandom)?;
        let key_file = create_key_file(key_path, &vault)?;
        if let Err(error) = self.file.save(content) {
            key_file.delete();
            return Err(error);
        }
        self.vault = vault;
        self.key_file = Some(key_file);
        Ok(())
    }

    pub fn key_path(&self) -> Option<&Path> {
        self.key_file.as_ref().map(StoredFile::path)
    }

    fn check_password(&self, password: &str) -> Result<()> {
        ensure!(
            self.vault.has_password(password),
            "the current password is wrong"
        );
        Ok(())
    }

    fn save(&mut self) -> Result<()> {
        self.file.save(self.vault.to_bytes(&mut OsRandom)?)
    }
}

fn create_key_file(path: &Path, vault: &OpenVault) -> Result<StoredFile> {
    let keys = vault.key_file().context("this vault has no key file")?;
    StoredFile::create(path, keys)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn entry(title: &str, username: &str) -> Entry {
        Entry {
            title: title.into(),
            username: username.into(),
            password: "secret".into(),
            website: String::new(),
            notes: String::new(),
        }
    }

    fn titles(app: &App, text: &str) -> Vec<String> {
        let found = app.search(text);
        found.iter().map(|(_, entry)| entry.title.clone()).collect()
    }

    #[test]
    fn keeps_entries_between_sessions() {
        let files = Files::new("entries");
        let path = &files.vault;

        let mut app = App::new(path.clone());
        assert!(app.change_entries(|_| ()).is_err());
        app.session = Some(files.create());
        app.change_entries(|entries| {
            entries.push(entry("mail", "Anna"));
            entries.push(entry("Bank", "anna@example.com"));
        })
        .unwrap();
        assert_eq!(titles(&app, ""), ["Bank", "mail"]);
        assert_eq!(titles(&app, "ANNA ma"), ["mail"]);
        assert!(titles(&app, "secret").is_empty());

        let session = app.session.as_mut().unwrap();
        assert!(session.change_password("wrong", "battery staple").is_err());
        session
            .change_password("correct horse", "battery staple")
            .unwrap();
        app.change_entries(|entries| {
            entries.remove(0);
        })
        .unwrap();

        // A failed save must not change what is shown.
        fs::write(path, "changed by another program").unwrap();
        assert!(app.change_entries(Vec::clear).is_err());
        assert_eq!(titles(&app, ""), ["Bank"]);

        let content = app.session.as_ref().unwrap().file.content().to_vec();
        fs::write(path, content).unwrap();
        assert!(files.unlock("correct horse").is_err());
        app.session = Some(files.unlock("battery staple").unwrap());
        assert_eq!(titles(&app, ""), ["Bank"]);
    }

    struct Files {
        vault: PathBuf,
        key: PathBuf,
    }

    impl Files {
        fn new(name: &str) -> Self {
            // The system's temporary folder may be on another drive than the project.
            let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-app");
            fs::create_dir_all(&folder).unwrap();
            let name = format!("{}-{name}", std::process::id());
            Self {
                vault: folder.join(format!("{name}.bin")),
                key: folder.join(format!("{name}.key")),
            }
        }

        fn prepared(&self) -> PathBuf {
            self.key.with_extension("key.new")
        }

        fn create(&self) -> Session {
            Session::create(&self.vault, &self.key, "correct horse").unwrap()
        }

        /// Creates a vault as version 0.2.0 did.
        fn create_old(&self) -> Session {
            let vault = OpenVault::create_without_key_file("correct horse", &mut OsRandom);
            let content = vault.unwrap().to_bytes(&mut OsRandom).unwrap();
            fs::write(&self.vault, content).unwrap();
            Session::unlock(&self.vault, None, "correct horse").unwrap()
        }

        fn unlock(&self, password: &str) -> Result<Session> {
            Session::unlock(&self.vault, Some(&self.key), password)
        }
    }

    impl Drop for Files {
        fn drop(&mut self) {
            for path in [&self.vault, &self.key, &self.prepared()] {
                let _ = fs::remove_file(path);
            }
        }
    }

    #[test]
    fn key_file_is_needed_to_unlock() {
        let files = Files::new("needed");
        files.create();
        assert!(App::new(files.vault.clone()).needs_key_file());
        assert_eq!(
            files.unlock("correct horse").unwrap().key_path(),
            Some(&*files.key)
        );
        assert!(files.unlock("wrong horse").is_err());
        assert!(Session::unlock(&files.vault, None, "correct horse").is_err());

        // Neither file is ever replaced by a new vault.
        let before = (
            fs::read(&files.vault).unwrap(),
            fs::read(&files.key).unwrap(),
        );
        let other = files.key.with_extension("other");
        assert!(Session::create(&files.vault, &files.key, "correct horse").is_err());
        assert!(Session::create(&files.vault, &other, "correct horse").is_err());
        assert!(!other.exists(), "nothing is left behind");
        let after = (
            fs::read(&files.vault).unwrap(),
            fs::read(&files.key).unwrap(),
        );
        assert!(before == after);
    }

    #[test]
    fn old_vault_gets_a_key_file() {
        let files = Files::new("added");
        let mut session = files.create_old();
        assert!(!App::new(files.vault.clone()).needs_key_file());
        session
            .change_password("correct horse", "battery staple")
            .unwrap();
        Session::unlock(&files.vault, None, "battery staple").unwrap();
        session
            .change_password("battery staple", "correct horse")
            .unwrap();

        let old = fs::read(&files.vault).unwrap();
        assert!(session.add_key_file("wrong horse", &files.key).is_err());
        assert!(!files.key.exists());

        // If the vault cannot be saved, there must be no key file either.
        fs::write(&files.vault, "changed by another program").unwrap();
        assert!(session.add_key_file("correct horse", &files.key).is_err());
        assert!(!files.key.exists() && session.key_path().is_none());
        fs::write(&files.vault, old).unwrap();

        session.add_key_file("correct horse", &files.key).unwrap();
        assert!(session.add_key_file("correct horse", &files.key).is_err());
        session.save().unwrap();
        assert!(Session::unlock(&files.vault, None, "correct horse").is_err());
        files.unlock("correct horse").unwrap();
    }

    #[test]
    fn password_change_replaces_both_files() {
        let files = Files::new("password");
        let mut session = files.create();
        let old_key = fs::read(&files.key).unwrap();
        session
            .change_password("correct horse", "battery staple")
            .unwrap();
        assert!(!files.prepared().exists());
        assert!(files.unlock("correct horse").is_err());
        files.unlock("battery staple").unwrap();

        // The key file is missing, for example because the USB stick was removed.
        let new_key = fs::read(&files.key).unwrap();
        let vault = fs::read(&files.vault).unwrap();
        fs::remove_file(&files.key).unwrap();
        assert!(
            session
                .change_password("battery staple", "third one")
                .is_err()
        );
        assert!(fs::read(&files.vault).unwrap() == vault);

        fs::write(&files.key, old_key).unwrap();
        assert!(
            session
                .change_password("battery staple", "third one")
                .is_err()
        );
        assert!(files.unlock("correct horse").is_err(), "the old key file");

        // The vault cannot be saved.
        fs::write(&files.key, &new_key).unwrap();
        fs::write(&files.vault, "changed by another program").unwrap();
        assert!(
            session
                .change_password("battery staple", "third one")
                .is_err()
        );
        assert!(fs::read(&files.key).unwrap() == new_key && !files.prepared().exists());
        fs::write(&files.vault, vault).unwrap();
        files.unlock("battery staple").unwrap();
    }

    #[test]
    fn survives_a_crash_while_changing_the_password() {
        let files = Files::new("crash");
        let mut session = files.create();
        let new = session
            .vault
            .with_password("battery staple", &mut OsRandom)
            .unwrap();

        // Stopped before the vault was saved: everything is as before.
        let key_file = session.key_file.as_mut().unwrap();
        key_file.prepare(new.key_file().unwrap()).unwrap();
        files.unlock("correct horse").unwrap();
        assert!(files.unlock("battery staple").is_err());

        // Stopped after the vault was saved: the new password works, and unlocking replaces
        // the key file.
        session
            .file
            .save(new.to_bytes(&mut OsRandom).unwrap())
            .unwrap();
        assert!(files.unlock("correct horse").is_err());
        assert!(files.prepared().exists());
        let mut session = files.unlock("battery staple").unwrap();
        assert!(!files.prepared().exists());
        session.save().unwrap();
        session
            .change_password("battery staple", "correct horse")
            .unwrap();
        files.unlock("correct horse").unwrap();
    }
}
