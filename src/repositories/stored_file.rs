//! The vault file or the key file on disk.

use std::path::{Path, PathBuf};

use anyhow::{Result, ensure};

use super::files;

pub struct StoredFile {
    path: PathBuf,
    /// The content as this program last read or wrote it.
    content: Vec<u8>,
    /// New content that is on disk, but has not replaced the file yet.
    prepared: Option<Vec<u8>>,
}

impl StoredFile {
    /// Creates a new file. An existing one is never replaced.
    pub fn create(path: &Path, content: Vec<u8>) -> Result<Self> {
        files::create(path, &content)?;
        Ok(Self::new(path, content))
    }

    pub fn load(path: &Path) -> Result<Self> {
        Ok(Self::new(path, files::read(path)?))
    }

    /// Loads the new content of a file that could not be replaced, because the program was
    /// stopped between [`Self::prepare`] and [`Self::finish`].
    pub fn load_prepared(path: &Path) -> Option<Self> {
        let prepared = files::read(&files::prepared(path)).ok()?;
        Some(Self {
            prepared: Some(prepared),
            ..Self::new(path, Vec::new())
        })
    }

    fn new(path: &Path, content: Vec<u8>) -> Self {
        Self {
            path: path.to_owned(),
            content,
            prepared: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn content(&self) -> &[u8] {
        self.prepared.as_ref().unwrap_or(&self.content)
    }

    /// Replaces the content, unless another program changed the file in the meantime.
    pub fn save(&mut self, content: Vec<u8>) -> Result<()> {
        self.prepare(content)?;
        self.finish().inspect_err(|_| self.cancel())
    }

    /// The first half of [`Self::save`]. After this, [`Self::finish`] is unlikely to fail.
    pub fn prepare(&mut self, content: Vec<u8>) -> Result<()> {
        if self.prepared.is_some() {
            // It may be the only copy of the current content, so it must not get lost.
            self.finish()?;
        }
        ensure!(
            files::read(&self.path)? == self.content,
            "another program changed {}, so nothing was saved. Lock the vault and unlock it \
             again to see the current version",
            self.path.display()
        );
        files::prepare(&self.path, &content)?;
        self.prepared = Some(content);
        Ok(())
    }

    /// The second half of [`Self::save`]. If it fails, it can be repeated.
    pub fn finish(&mut self) -> Result<()> {
        if self.prepared.is_some() {
            files::finish(&self.path)?;
        }
        if let Some(content) = self.prepared.take() {
            self.content = content;
        }
        Ok(())
    }

    /// Undoes [`Self::prepare`].
    pub fn cancel(&mut self) {
        if self.prepared.take().is_some() {
            files::remove(&files::prepared(&self.path));
        }
    }

    pub fn delete(self) {
        files::remove(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn never_overwrites_unseen_changes() {
        // The system's temporary folder may be on another drive than the project.
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-stored-file");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("{}.bin", std::process::id()));

        let mut first = StoredFile::create(&path, b"1".to_vec()).unwrap();
        assert!(StoredFile::create(&path, b"x".to_vec()).is_err());
        let mut second = StoredFile::load(&path).unwrap();
        second.save(b"2".to_vec()).unwrap();
        second.save(b"3".to_vec()).unwrap();
        assert!(first.save(b"4".to_vec()).is_err());

        let content = StoredFile::load(&path).unwrap().content().to_vec();
        fs::remove_file(&path).unwrap();
        assert_eq!(content, b"3");
    }

    #[cfg(unix)]
    #[test]
    fn only_the_owner_can_read_the_file() {
        use std::os::unix::fs::PermissionsExt;

        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-stored-file");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("{}-mode.bin", std::process::id()));
        let mode = || fs::metadata(&path).unwrap().permissions().mode() & 0o777;

        let mut file = StoredFile::create(&path, b"1".to_vec()).unwrap();
        let created = mode();
        file.save(b"2".to_vec()).unwrap();
        let replaced = mode();
        fs::remove_file(&path).unwrap();
        assert_eq!((created, replaced), (0o600, 0o600));
    }
}
