//! Files on disk that only their owner can read. On Windows, that depends on the folder.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};

pub fn read(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).with_context(|| format!("cannot read {}", path.display()))
}

/// Creates a new file. An existing one is never replaced.
pub fn create(path: &Path, bytes: &[u8]) -> Result<()> {
    write(path, bytes, OpenOptions::new().create_new(true))
}

/// Where the new content of a file is until [`finish`] replaces the old one.
pub fn prepared(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".new");
    name.into()
}

/// Writes the new content of a file next to it.
pub fn prepare(path: &Path, bytes: &[u8]) -> Result<()> {
    let options = &mut OpenOptions::new();
    write(&prepared(path), bytes, options.create(true).truncate(true))
}

/// Replaces a file with its prepared content. This is a single step, so that a crash leaves
/// either the old or the new content.
pub fn finish(path: &Path) -> Result<()> {
    fs::rename(prepared(path), path).with_context(|| format!("cannot replace {}", path.display()))
}

pub fn remove(path: &Path) {
    // There is nothing to do if this fails, because the file is not needed.
    let _ = fs::remove_file(path);
}

fn write(path: &Path, bytes: &[u8], options: &mut OpenOptions) -> Result<()> {
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(options, 0o600);
    let mut file = options
        .write(true)
        .open(path)
        .with_context(|| format!("cannot create {}", path.display()))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        // Half a file would only be in the way.
        .inspect_err(|_| remove(path))
        .with_context(|| format!("cannot write {}", path.display()))
}
