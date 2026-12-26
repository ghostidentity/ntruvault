//! Copying passwords without leaving them in the clipboard.

use anyhow::{Context, Result};
use arboard::Clipboard;
use zeroize::Zeroizing;

#[derive(Default)]
pub struct SecretClipboard {
    clipboard: Option<Clipboard>,
    /// The secret that this program copied last.
    secret: Option<Zeroizing<String>>,
    copies: u64,
}

impl SecretClipboard {
    pub fn copy(&mut self, text: &str) -> Result<()> {
        self.open()?
            .set_text(text)
            .context("cannot copy to the clipboard")
    }

    /// Copies a secret, and keeps it out of the clipboard history. The result identifies
    /// this copy.
    pub fn copy_secret(&mut self, text: &str) -> Result<u64> {
        #[cfg(target_os = "macos")]
        use arboard::SetExtApple;
        #[cfg(target_os = "linux")]
        use arboard::SetExtLinux;
        #[cfg(windows)]
        use arboard::SetExtWindows;

        let set = self.open()?.set();
        #[cfg(windows)]
        let set = set.exclude_from_cloud().exclude_from_monitoring();
        set.exclude_from_history()
            .text(text)
            .context("cannot copy to the clipboard")?;

        self.secret = Some(Zeroizing::new(text.to_owned()));
        self.copies += 1;
        Ok(self.copies)
    }

    /// Removes a copied secret, unless another one was copied since. Returns whether it
    /// was still there.
    pub fn clear_copy(&mut self, copy: u64) -> bool {
        copy == self.copies && self.clear()
    }

    /// Removes the last copied secret, unless the clipboard has other content by now.
    pub fn clear(&mut self) -> bool {
        let Some(secret) = self.secret.take() else {
            return false;
        };
        self.open().is_ok_and(|clipboard| {
            let current = clipboard.get_text().map(Zeroizing::new);
            current.is_ok_and(|current| current == secret) && clipboard.clear().is_ok()
        })
    }

    fn open(&mut self) -> Result<&mut Clipboard> {
        if self.clipboard.is_none() {
            self.clipboard = Some(Clipboard::new().context("cannot open the clipboard")?);
        }
        Ok(self.clipboard.as_mut().expect("it was just opened"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "it changes the clipboard"]
    fn removes_only_its_own_secrets() {
        let mut other = Clipboard::new().unwrap();
        let mut clipboard = SecretClipboard::default();

        let first = clipboard.copy_secret("first").unwrap();
        let second = clipboard.copy_secret("second").unwrap();
        assert!(!clipboard.clear_copy(first));
        assert_eq!(other.get_text().unwrap(), "second");
        assert!(clipboard.clear_copy(second));
        assert!(other.get_text().is_err());

        clipboard.copy_secret("third").unwrap();
        other.set_text("something else").unwrap();
        assert!(!clipboard.clear());
        assert_eq!(other.get_text().unwrap(), "something else");
        clipboard.copy("user name").unwrap();
        assert!(!clipboard.clear());
        assert_eq!(other.get_text().unwrap(), "user name");
    }
}
