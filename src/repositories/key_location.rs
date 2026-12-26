//! Remembers where the key file of a vault is, in a small text file next to the vault.
//!
//! This only saves the user from choosing it again, so problems are ignored.

use std::path::Path;

use super::files;

pub fn load(vault: &Path) -> Option<String> {
    let content = files::read(&vault.with_extension("keypath")).ok()?;
    let text = String::from_utf8(content).ok()?;
    Some(text.trim().to_owned())
}

pub fn save(vault: &Path, key_file: &Path) {
    let text = key_file.display().to_string();
    if load(vault).as_ref() != Some(&text) {
        let path = vault.with_extension("keypath");
        let _ = files::prepare(&path, text.as_bytes()).and_then(|()| files::finish(&path));
    }
}
