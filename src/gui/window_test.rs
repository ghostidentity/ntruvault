//! Clicks and types in the real window, which is drawn in memory instead of on the screen.
//!
//! Set `NTRUPLUS_SCREENSHOTS` to a folder to get pictures of the steps.

use std::{cell::Cell, env, fs, future::poll_fn, path::Path, task::Poll};

use i_slint_backend_testing::{ElementHandle, TestingBackend, TestingBackendOptions};
use slint::{
    LogicalSize,
    platform::{Key, PointerEventButton, WindowEvent},
};

use super::*;
use crate::services::vault::OpenVault;

struct Tester {
    program: Program,
    /// Comes first in the names of the pictures.
    name: &'static str,
    pictures: Cell<u32>,
}

impl Tester {
    fn new(vault: &Path, name: &'static str) -> Self {
        let program = open_window(vault.to_owned()).unwrap();
        program.ui.window().set_size(LogicalSize::new(940., 640.));
        program.ui.show().unwrap();
        Self {
            program,
            name,
            pictures: Cell::new(0),
        }
    }

    fn ui(&self) -> &AppWindow {
        &self.program.ui
    }

    /// Finds an element that can be used. The last one is on top.
    fn find(&self, label: &str) -> Option<ElementHandle> {
        ElementHandle::find_by_accessible_label(self.ui(), label)
            .filter(|element| element.accessible_enabled() != Some(false))
            .filter(|element| element.size().width > 0.)
            .last()
    }

    async fn click(&self, label: &str) {
        pause().await;
        // Lists create their rows when they are drawn.
        self.ui().window().take_snapshot().unwrap();
        let element = self.find(label);
        let element = element.unwrap_or_else(|| panic!("there is no “{label}” to click"));
        element.single_click(PointerEventButton::Left).await;
        pause().await;
    }

    fn press(&self, key: impl Into<SharedString>) {
        let (text, window) = (key.into(), self.ui().window());
        window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        window.dispatch_event(WindowEvent::KeyReleased { text });
    }

    /// Replaces the content of a text field.
    async fn enter(&self, label: &str, text: &str) {
        self.click(label).await;
        let window = self.ui().window();
        let control = SharedString::from(Key::Control);
        window.dispatch_event(WindowEvent::KeyPressed {
            text: control.clone(),
        });
        self.press("a");
        window.dispatch_event(WindowEvent::KeyReleased { text: control });
        self.press(Key::Backspace);
        for c in text.chars() {
            self.press(c);
        }
        pause().await;
    }

    /// Waits until a password was processed.
    async fn finish(&self) {
        while self.ui().get_busy() {
            pause().await;
        }
        pause().await;
    }

    fn titles(&self) -> Vec<String> {
        let rows = self.ui().get_rows();
        slint::Model::iter(&rows)
            .map(|row| row.title.into())
            .collect()
    }

    async fn picture(&self, name: &str) {
        let Some(folder) = env::var_os("NTRUPLUS_SCREENSHOTS") else {
            return;
        };
        // New elements appear when the window is drawn. Then wait for the end of animations.
        self.ui().window().take_snapshot().unwrap();
        for _ in 0..15 {
            pause().await;
        }
        self.pictures.set(self.pictures.get() + 1);
        let picture = self.ui().window().take_snapshot().unwrap();
        let mut file = format!("P6 {} {} 255\n", picture.width(), picture.height()).into_bytes();
        file.extend(picture.as_slice().iter().flat_map(|p| [p.r, p.g, p.b]));
        let name = format!("{}-{:02}-{name}.ppm", self.name, self.pictures.get());
        fs::write(Path::new(&folder).join(name), file).unwrap();
    }
}

/// Lets the window react.
async fn pause() {
    let mut started = false;
    poll_fn(|context| {
        if started {
            return Poll::Ready(());
        }
        started = true;
        let waker = context.waker().clone();
        Timer::single_shot(Duration::from_millis(20), move || waker.wake());
        Poll::Pending
    })
    .await;
}

#[test]
fn window_works() {
    let options = TestingBackendOptions {
        threading: true,
        renderer_name: Some("software".into()),
        ..Default::default()
    };
    slint::platform::set_platform(Box::new(TestingBackend::new(options))).unwrap();

    // The system's temporary folder may be on another drive than the project.
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-window");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(format!("{}.bin", std::process::id()));
    let old_path = folder.join(format!("{}-old.bin", std::process::id()));

    let (vault, old_vault) = (path.clone(), old_path.clone());
    slint::spawn_local(async move {
        let tester = Tester::new(&vault, "new");
        create_vault(&tester, &vault).await;
        edit_entries(&tester).await;
        ask_about_unsaved_changes(&tester).await;
        lock_and_unlock(&tester, &vault).await;
        change_password(&tester).await;
        choose_key_file(&tester, &vault).await;
        lock_automatically(&tester).await;
        add_key_file_to_old_vault(&old_vault).await;
        slint::quit_event_loop().unwrap();
    })
    .unwrap();
    slint::run_event_loop_until_quit().unwrap();
    for vault in [path, old_path] {
        for extension in ["bin", "key", "keypath"] {
            fs::remove_file(vault.with_extension(extension)).unwrap();
        }
    }
}

/// The location of the key file as the window shows it.
fn key_text(vault: &Path) -> String {
    let key = path::absolute(vault.with_extension("key")).unwrap();
    key.display().to_string()
}

async fn create_vault(t: &Tester, vault: &Path) {
    pause().await;
    assert_eq!(t.ui().get_screen(), Screen::Create);
    assert!(t.find("Create vault").is_none(), "no password was entered");
    t.picture("create").await;

    t.enter("Master password", "short").await;
    t.click("Create vault").await;
    assert!(t.ui().get_error().contains("at least 8"));
    t.enter("Master password", "correct horse").await;
    t.enter("Repeat the master password", "something else")
        .await;
    t.click("Create vault").await;
    assert!(t.ui().get_error().contains("different"));
    t.picture("create-error").await;

    t.enter("Repeat the master password", "correct horse").await;
    t.press(Key::Return);
    assert!(t.ui().get_error().contains("location for the key file"));
    t.enter("Key file", "https://example.com/vault.key").await;
    t.press(Key::Return);
    assert!(t.ui().get_error().contains("web address"));
    t.picture("create-web-address").await;

    assert!(!vault.exists(), "there is no vault without a key file");
    t.enter("Key file", &key_text(vault)).await;
    t.click("Create vault").await;
    assert!(t.ui().get_busy());
    pause().await;
    t.picture("create-busy").await;
    t.finish().await;
    assert_eq!(t.ui().get_screen(), Screen::Vault);
    assert!(vault.with_extension("key").exists());
    t.picture("backup").await;
    t.click("Understood").await;
    assert!(t.find("Add key file").is_none());
    t.picture("empty").await;
}

async fn edit_entries(t: &Tester) {
    t.click("New").await;
    assert!(t.find("Save").is_none(), "nothing was entered");
    t.enter("User name", "Anna 안녕").await;
    t.click("Save").await;
    assert_eq!(t.ui().get_error(), "Enter a title first.");

    t.enter("Title", "Mail").await;
    t.click("Generate").await;
    t.picture("generate").await;
    t.click("Use").await;
    let details = t.ui().get_details();
    assert_eq!(details.username, "Anna 안녕");
    assert_eq!(details.password.len(), 20);
    t.enter("Website", "https://mail.example.com").await;
    t.enter("Notes", "first line").await;
    t.click("Save").await;
    assert_eq!(t.titles(), ["Mail"]);
    assert_eq!(t.ui().get_status(), "Saved.");
    t.picture("saved").await;

    for title in [
        "Bank",
        "Library",
        "a very long title that does not fit into the list",
    ] {
        t.click("New").await;
        t.enter("Title", title).await;
        t.enter("User name", "anna@example.com").await;
        t.click("Save").await;
    }
    let all = [
        "a very long title that does not fit into the list",
        "Bank",
        "Library",
        "Mail",
    ];
    assert_eq!(t.titles(), all);

    t.enter("Search", "example mail").await;
    assert_eq!(t.titles(), ["Mail"]);
    t.enter("Search", "nothing like this").await;
    assert!(t.titles().is_empty());
    t.enter("Search", "").await;
    assert_eq!(t.titles(), all);

    t.click("Mail").await;
    assert_eq!(t.ui().get_details().notes, "first line");
    t.click("Show password").await;
    t.picture("selected").await;
    let window = t.ui().window();
    window.set_size(LogicalSize::new(820., 580.));
    t.picture("smallest").await;
    window.set_size(LogicalSize::new(1500., 900.));
    t.picture("large").await;
    window.set_size(LogicalSize::new(940., 640.));

    t.click("Library").await;
    assert!(
        t.find("Hide password").is_none(),
        "the next password is hidden"
    );
    t.click("Delete").await;
    t.picture("delete").await;
    t.press(Key::Escape);
    pause().await;
    assert!(t.find("Cancel").is_none());
    assert_eq!(t.titles().len(), 4);
    t.click("Delete").await;
    t.click("Delete").await;
    assert_eq!(t.titles().len(), 3);
    assert!(!t.titles().contains(&"Library".to_owned()));
    assert!(!t.ui().get_editing());
}

async fn ask_about_unsaved_changes(t: &Tester) {
    t.click("Mail").await;
    t.enter("Notes", "changed").await;
    t.click("Bank").await;
    t.picture("unsaved").await;
    assert_eq!(t.ui().get_details().title, "Mail");
    t.click("Cancel").await;
    assert_eq!(t.ui().get_details().notes, "changed");

    t.click("Bank").await;
    t.click("Discard").await;
    assert_eq!(t.ui().get_details().title, "Bank");
    t.click("Mail").await;
    assert_eq!(t.ui().get_details().notes, "first line");

    t.enter("Notes", "second line").await;
    // The same as closing the window.
    t.ui().invoke_request_close();
    pause().await;
    t.click("Cancel").await;
    t.click("Lock").await;
    // The one in the dialog is on top of the one in the editor.
    t.click("Save").await;
    assert_eq!(t.ui().get_screen(), Screen::Unlock);
}

async fn lock_and_unlock(t: &Tester, path: &Path) {
    assert!(t.titles().is_empty());
    assert_eq!(t.ui().get_details(), Details::default());
    assert_eq!(t.ui().get_saved_details(), Details::default());
    assert!(lock(&t.program.app).session.is_none());

    t.enter("Master password", "wrong horse").await;
    t.press(Key::Return);
    t.finish().await;
    assert!(
        t.ui().get_error().contains("Wrong password")
            || t.ui().get_error().contains("wrong password")
    );
    t.picture("unlock-error").await;

    // Change a byte of the signed part.
    let content = fs::read(path).unwrap();
    let mut modified = content.clone();
    let end = modified.len() - 5000;
    modified[end] ^= 1;
    fs::write(path, modified).unwrap();
    t.enter("Master password", "correct horse").await;
    t.click("Unlock").await;
    t.finish().await;
    assert!(t.ui().get_error().contains("signature is not valid"));
    assert_eq!(t.ui().get_screen(), Screen::Unlock);
    t.picture("modified").await;

    fs::write(path, content).unwrap();
    t.click("Unlock").await;
    t.finish().await;
    assert_eq!(t.ui().get_screen(), Screen::Vault);
    assert_eq!(t.titles().len(), 3);
    t.click("Mail").await;
    assert_eq!(t.ui().get_details().notes, "second line");
}

async fn change_password(t: &Tester) {
    t.click("Change password").await;
    t.enter("Current password", "wrong horse").await;
    t.enter("New password", "battery staple").await;
    t.enter("Repeat the new password", "battery staple").await;
    t.click("Change").await;
    t.finish().await;
    assert!(t.ui().get_error().contains("current password is wrong"));
    t.picture("change-password").await;
    t.enter("Current password", "correct horse").await;
    t.press(Key::Return);
    t.finish().await;
    assert_eq!(t.ui().get_status(), "The master password was changed.");
    t.picture("backup-again").await;
    t.click("Understood").await;
    assert_eq!(t.titles().len(), 3);

    t.click("Lock").await;
    t.enter("Master password", "correct horse").await;
    t.press(Key::Return);
    t.finish().await;
    assert_eq!(t.ui().get_screen(), Screen::Unlock);
    t.enter("Master password", "battery staple").await;
    t.press(Key::Return);
    t.finish().await;
    assert_eq!(t.titles().len(), 3);
}

async fn choose_key_file(t: &Tester, vault: &Path) {
    let key_text = key_text(vault);
    t.click("Lock").await;
    assert_eq!(t.ui().get_key_path(), key_text);
    t.picture("unlock").await;
    t.enter("Key file", "").await;
    t.enter("Master password", "battery staple").await;
    t.press(Key::Return);
    assert!(t.ui().get_error().contains("location for the key file"));
    t.enter("Key file", &vault.display().to_string()).await;
    t.press(Key::Return);
    t.finish().await;
    assert!(t.ui().get_error().contains("not a key file"));
    t.enter("Key file", &format!("\"{key_text}\"")).await;
    t.press(Key::Return);
    t.finish().await;
    assert_eq!(t.ui().get_screen(), Screen::Vault);
    assert_eq!(t.titles().len(), 3);

    // The next start of the program finds the key file again.
    let next = open_window(vault.to_owned()).unwrap().ui;
    assert!(next.get_needs_key_file());
    assert_eq!(next.get_key_path(), key_text);
}

/// Vaults from version 0.2.0 have no key file.
async fn add_key_file_to_old_vault(vault: &Path) {
    let mut old = OpenVault::create_without_key_file("correct horse", &mut OsRandom).unwrap();
    let mut entry = Entry::default();
    entry.title = "Mail".into();
    old.entries_mut().push(entry);
    fs::write(vault, old.to_bytes(&mut OsRandom).unwrap()).unwrap();

    let t = &Tester::new(vault, "old");
    pause().await;
    assert!(t.find("Key file").is_none());
    t.enter("Master password", "correct horse").await;
    t.press(Key::Return);
    t.finish().await;
    assert_eq!(t.titles(), ["Mail"]);
    t.picture("vault").await;

    t.click("Add key file").await;
    t.enter("Key file", &key_text(vault)).await;
    t.enter("Master password", "wrong horse").await;
    t.click("Add").await;
    t.finish().await;
    assert!(t.ui().get_error().contains("password is wrong"));
    t.picture("add-key-file").await;
    t.enter("Master password", "correct horse").await;
    t.press(Key::Return);
    t.finish().await;
    t.click("Understood").await;
    assert!(t.find("Add key file").is_none());

    t.click("Lock").await;
    assert_eq!(t.ui().get_key_path(), key_text(vault));
    t.enter("Master password", "correct horse").await;
    t.press(Key::Return);
    t.finish().await;
    assert_eq!(t.titles(), ["Mail"]);
}

async fn lock_automatically(t: &Tester) {
    t.click("New").await;
    t.enter("Notes", "typed before leaving").await;
    lock_if_inactive(t.ui(), &t.program.app, LOCK_AFTER);
    assert_eq!(t.ui().get_screen(), Screen::Vault);
    lock_if_inactive(t.ui(), &t.program.app, Duration::ZERO);
    assert_eq!(t.ui().get_screen(), Screen::Unlock);
    assert_eq!(t.ui().get_error(), "");

    pause().await;
    t.enter("Master password", "battery staple").await;
    t.press(Key::Return);
    t.finish().await;
    t.click("Untitled").await;
    assert_eq!(t.ui().get_details().notes, "typed before leaving");
}
