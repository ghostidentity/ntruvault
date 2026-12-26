//! The window. What it looks like is defined in `ui/app.slint`.

mod app;
mod clipboard;
#[cfg(test)]
mod window_test;

use std::{
    cell::RefCell,
    path::{self, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex, MutexGuard},
    thread,
    time::Duration,
};

use crate::{
    models::proto::Entry,
    repositories::key_location,
    services::{key_protection::check_new_password, password_generator, random::OsRandom},
};
use anyhow::Result;
use slint::{CloseRequestResponse, ModelRc, SharedString, Timer, TimerMode, VecModel};
use zeroize::Zeroizing;

use app::{App, Session};
use clipboard::SecretClipboard;

slint::include_modules!();

/// The vault locks itself after this time without any activity.
const LOCK_AFTER: Duration = Duration::from_secs(5 * 60);
/// Copied passwords stay in the clipboard for this time.
const CLEAR_CLIPBOARD_AFTER: Duration = Duration::from_secs(30);

/// The number of colors in `Theme.tints`.
const TINTS: u32 = 8;

type Shared = Arc<Mutex<App>>;

struct Program {
    ui: AppWindow,
    #[cfg_attr(not(test), expect(dead_code, reason = "the test looks into it"))]
    app: Shared,
    clipboard: Rc<RefCell<SecretClipboard>>,
    _lock_timer: Timer,
}

/// Shows the window until the user closes it.
pub fn run(vault: PathBuf) -> Result<()> {
    let program = open_window(vault)?;
    let result = program.ui.run();
    program.clipboard.borrow_mut().clear();
    Ok(result?)
}

fn open_window(path: PathBuf) -> Result<Program> {
    let ui = AppWindow::new()?;
    ui.set_vault_path(path.display().to_string().into());
    ui.set_screen(if path.exists() {
        Screen::Unlock
    } else {
        Screen::Create
    });
    let app = App::new(path);
    if app.needs_key_file() {
        ui.set_needs_key_file(true);
        ui.set_key_path(key_location::load(app.path()).unwrap_or_default().into());
    }
    let app = Arc::new(Mutex::new(app));
    let clipboard = Rc::new(RefCell::new(SecretClipboard::default()));

    show_avatars(&ui);
    connect_session(&ui, &app);
    connect_key_file(&ui, &app);
    connect_entries(&ui, &app);
    connect_clipboard(&ui, &clipboard);
    let lock_timer = Timer::default();
    lock_timer.start(TimerMode::Repeated, Duration::from_secs(5), {
        let (weak, app) = (ui.as_weak(), app.clone());
        move || lock_if_inactive(&weak.unwrap(), &app, LOCK_AFTER)
    });
    Ok(Program {
        ui,
        app,
        clipboard,
        _lock_timer: lock_timer,
    })
}

/// The letter and the color that make an entry easy to recognize in the list.
fn show_avatars(ui: &AppWindow) {
    let entries = ui.global::<Entries>();
    entries.on_initial(|title| {
        let first = title.trim().chars().next().unwrap_or('?');
        first.to_uppercase().collect::<String>().into()
    });
    entries.on_tint(|title| {
        let sum: u32 = title.trim().bytes().map(u32::from).sum();
        (sum % TINTS).cast_signed()
    });
}

fn lock(app: &Shared) -> MutexGuard<'_, App> {
    app.lock().expect("no thread panics while using the app")
}

/// Creating, unlocking, locking and closing.
fn connect_session(ui: &AppWindow, app: &Shared) {
    ui.on_create({
        let (weak, app) = (ui.as_weak(), app.clone());
        move |password, repeated| {
            let ui = weak.unwrap();
            if let Err(error) = check_new_password(&password) {
                return ui.set_error(sentence(&error));
            }
            if password != repeated {
                return ui.set_error("The passwords are different.".into());
            }
            let key_path = match key_path(&ui) {
                Ok(key_path) => key_path,
                Err(error) => return ui.set_error(error.into()),
            };
            let (path, password) = (lock(&app).path().to_owned(), secret(password));
            start_session(&ui, &app, true, move || {
                Session::create(&path, &key_path, &password)
            });
        }
    });
    ui.on_unlock({
        let (weak, app) = (ui.as_weak(), app.clone());
        move |password| {
            let ui = weak.unwrap();
            let key_path = match ui.get_needs_key_file().then(|| key_path(&ui)).transpose() {
                Ok(key_path) => key_path,
                Err(error) => return ui.set_error(error.into()),
            };
            let (path, password) = (lock(&app).path().to_owned(), secret(password));
            start_session(&ui, &app, false, move || {
                Session::unlock(&path, key_path.as_deref(), &password)
            });
        }
    });
    ui.on_change_password({
        let (weak, app) = (ui.as_weak(), app.clone());
        move |current, password, repeated| {
            let ui = weak.unwrap();
            if let Err(error) = check_new_password(&password) {
                return ui.set_error(sentence(&error));
            }
            if password != repeated {
                return ui.set_error("The new passwords are different.".into());
            }
            let (current, password) = (secret(current), secret(password));
            change_session(
                &ui,
                &app,
                move |session| session.change_password(&current, &password),
                |ui| {
                    ui.invoke_close_dialog();
                    ui.set_status("The master password was changed.".into());
                    if ui.get_has_key_file() {
                        ui.invoke_remind_of_backup(true);
                    }
                },
            );
        }
    });
    ui.on_lock({
        let (weak, app) = (ui.as_weak(), app.clone());
        move || lock_vault(&weak.unwrap(), &app)
    });
    ui.on_activity({
        let app = app.clone();
        move || lock(&app).note_activity()
    });

    ui.on_quit(|| {
        slint::quit_event_loop().expect("the event loop is running");
    });
    ui.window().on_close_requested({
        let weak = ui.as_weak();
        move || {
            // This closes the window, unless there are unsaved changes.
            weak.unwrap().invoke_request_close();
            CloseRequestResponse::KeepWindowShown
        }
    });
}

/// Choosing where the key file is, and moving the keys of an existing vault into one.
fn connect_key_file(ui: &AppWindow, app: &Shared) {
    ui.on_choose_key_file({
        let weak = ui.as_weak();
        move |new| {
            let ui = weak.unwrap();
            ui.invoke_activity();
            let dialog = rfd::AsyncFileDialog::new()
                .set_parent(&ui.window().window_handle())
                .add_filter("Key file", &["key"]);
            let weak = weak.clone();
            slint::spawn_local(async move {
                let file = if new {
                    let dialog = dialog.set_title("Save the key file");
                    dialog.set_file_name("vault.key").save_file().await
                } else {
                    dialog.set_title("Choose the key file").pick_file().await
                };
                if let Some((file, ui)) = file.zip(weak.upgrade()) {
                    ui.set_key_path(file.path().display().to_string().into());
                    ui.invoke_activity();
                }
            })
            .expect("the event loop is running");
        }
    });
    ui.on_add_key_file({
        let (weak, app) = (ui.as_weak(), app.clone());
        move |password| {
            let ui = weak.unwrap();
            let key_path = match key_path(&ui) {
                Ok(key_path) => key_path,
                Err(error) => return ui.set_error(error.into()),
            };
            let password = secret(password);
            change_session(
                &ui,
                &app,
                move |session| session.add_key_file(&password, &key_path),
                |ui| ui.invoke_remind_of_backup(false),
            );
        }
    });
}

/// The location of the key file that is entered in the window, or what is wrong with it.
fn key_path(ui: &AppWindow) -> Result<PathBuf, &'static str> {
    let text = ui.get_key_path();
    // Windows copies paths with quotation marks.
    let text = text.trim().trim_matches('"');
    if text.contains("://") {
        return Err("The key file cannot be at a web address. Choose a file instead.");
    }
    // This fails if there is no text.
    path::absolute(text).map_err(|_| "Choose a location for the key file first.")
}

/// Showing and changing entries.
fn connect_entries(ui: &AppWindow, app: &Shared) {
    ui.on_search_changed({
        let (weak, app) = (ui.as_weak(), app.clone());
        move || show_rows(&weak.unwrap(), &app)
    });
    ui.on_select({
        let (weak, app) = (ui.as_weak(), app.clone());
        move |index| {
            let Ok(position) = usize::try_from(index) else {
                return;
            };
            let entry = lock(&app).entries().get(position).cloned();
            if let Some(entry) = entry {
                show_details(&weak.unwrap(), index, details(&entry));
            }
        }
    });
    ui.on_new({
        let weak = ui.as_weak();
        move || show_details(&weak.unwrap(), -1, Details::default())
    });
    ui.on_save({
        let (weak, app) = (ui.as_weak(), app.clone());
        move || save(&weak.unwrap(), &app)
    });
    ui.on_delete({
        let (weak, app) = (ui.as_weak(), app.clone());
        move || {
            let ui = weak.unwrap();
            let Ok(position) = usize::try_from(ui.get_selected()) else {
                return;
            };
            let result = lock(&app).change_entries(|entries| {
                entries.remove(position);
            });
            match result {
                Ok(()) => {
                    hide_details(&ui);
                    show_rows(&ui, &app);
                }
                Err(error) => ui.set_error(sentence(&error)),
            }
        }
    });
    ui.on_generate(|length, symbols| {
        let length = usize::try_from(length).expect("the slider has a positive minimum");
        password_generator::generate(length, symbols, &mut OsRandom)
            .as_str()
            .into()
    });
}

fn connect_clipboard(ui: &AppWindow, clipboard: &Rc<RefCell<SecretClipboard>>) {
    ui.on_copy_username({
        let (weak, clipboard) = (ui.as_weak(), clipboard.clone());
        move || {
            let ui = weak.unwrap();
            ui.invoke_activity();
            match clipboard.borrow_mut().copy(&ui.get_details().username) {
                Ok(_) => ui.set_status("The user name was copied.".into()),
                Err(error) => ui.set_error(sentence(&error)),
            }
        }
    });
    ui.on_copy_password({
        let (weak, clipboard) = (ui.as_weak(), clipboard.clone());
        move || {
            let ui = weak.unwrap();
            ui.invoke_activity();
            let copied = clipboard
                .borrow_mut()
                .copy_secret(&ui.get_details().password);
            match copied {
                Ok(copy) => {
                    let seconds = CLEAR_CLIPBOARD_AFTER.as_secs();
                    ui.set_error("".into());
                    ui.set_status(
                        format!("The password was copied. It is removed in {seconds} seconds.")
                            .into(),
                    );
                    let (weak, clipboard) = (weak.clone(), clipboard.clone());
                    Timer::single_shot(CLEAR_CLIPBOARD_AFTER, move || {
                        if clipboard.borrow_mut().clear_copy(copy)
                            && let Some(ui) = weak.upgrade()
                        {
                            ui.set_status("The password was removed from the clipboard.".into());
                        }
                    });
                }
                Err(error) => ui.set_error(sentence(&error)),
            }
        }
    });
}

fn lock_if_inactive(ui: &AppWindow, app: &Shared, time: Duration) {
    if !lock(app).is_inactive_for(time) {
        return;
    }

    // Nobody is there to answer a question, so save the changes.
    let mut problem = SharedString::default();
    if ui.get_dirty() {
        let mut details = ui.get_details();
        if details.title.trim().is_empty() {
            details.title = "Untitled".into();
            ui.set_details(details);
        }
        if !save(ui, app) {
            problem = format!("Your last changes were lost. {}", ui.get_error()).into();
        }
    }
    lock_vault(ui, app);
    ui.set_error(problem);
}

/// Creates or unlocks a session in the background, and then shows it.
fn start_session(
    ui: &AppWindow,
    app: &Shared,
    is_new: bool,
    start: impl FnOnce() -> Result<Session> + Send + 'static,
) {
    let app = app.clone();
    run_in_background(ui, start, move |ui, result| match result {
        Ok(session) => {
            {
                let mut app = lock(&app);
                app.session = Some(session);
                app.note_activity();
            }
            show_key_file(ui, &app);
            show_rows(ui, &app);
            ui.set_screen(Screen::Vault);
            if is_new {
                ui.invoke_remind_of_backup(false);
            }
        }
        Err(error) => {
            // Another program may have replaced the vault file.
            ui.set_needs_key_file(lock(&app).needs_key_file());
            ui.set_error(sentence(&error));
        }
    });
}

/// Changes the keys of the unlocked vault in the background.
fn change_session(
    ui: &AppWindow,
    app: &Shared,
    change: impl FnOnce(&mut Session) -> Result<()> + Send + 'static,
    done: impl FnOnce(&AppWindow) + Send + 'static,
) {
    let Some(mut session) = lock(app).session.take() else {
        return;
    };
    let app = app.clone();
    run_in_background(
        ui,
        move || {
            let result = change(&mut session);
            (session, result)
        },
        move |ui, (session, result)| {
            lock(&app).session = Some(session);
            show_key_file(ui, &app);
            match result {
                Ok(()) => done(ui),
                Err(error) => ui.set_error(sentence(&error)),
            }
        },
    );
}

/// Shows where the key file of the unlocked vault is, and remembers it for the next time.
fn show_key_file(ui: &AppWindow, app: &Shared) {
    let app = lock(app);
    let key_path = app.session.as_ref().and_then(Session::key_path);
    ui.set_has_key_file(key_path.is_some());
    if let Some(key_path) = key_path {
        ui.set_key_path(key_path.display().to_string().into());
        key_location::save(app.path(), key_path);
    }
}

/// Processing a password takes a moment, during which the window has to keep working.
fn run_in_background<T: Send + 'static>(
    ui: &AppWindow,
    task: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(&AppWindow, T) + Send + 'static,
) {
    ui.set_error("".into());
    ui.set_busy(true);
    let weak = ui.as_weak();
    thread::spawn(move || {
        let result = task();
        // This only fails if the window was closed in the meantime.
        let _ = weak.upgrade_in_event_loop(move |ui| {
            ui.set_busy(false);
            done(&ui, result);
        });
    });
}

fn save(ui: &AppWindow, app: &Shared) -> bool {
    let details = ui.get_details();
    if details.title.trim().is_empty() {
        ui.set_error("Enter a title first.".into());
        return false;
    }

    let entry = Entry {
        title: details.title.to_string(),
        username: details.username.to_string(),
        password: details.password.to_string(),
        website: details.website.to_string(),
        notes: details.notes.to_string(),
    };
    let selected = usize::try_from(ui.get_selected()).ok();
    let mut position = 0;
    let result = lock(app).change_entries(|entries| {
        if let Some(selected) = selected {
            entries[selected] = entry;
            position = selected;
        } else {
            entries.push(entry);
            position = entries.len() - 1;
        }
    });
    if let Err(error) = result {
        ui.set_error(sentence(&error));
        return false;
    }

    let index = i32::try_from(position).expect("there are fewer entries than that");
    show_details(ui, index, details);
    show_rows(ui, app);
    ui.set_status("Saved.".into());
    true
}

fn lock_vault(ui: &AppWindow, app: &Shared) {
    {
        let mut app = lock(app);
        app.session = None;
        ui.set_needs_key_file(app.needs_key_file());
    }
    hide_details(ui);
    ui.set_search("".into());
    show_rows(ui, app);
    ui.invoke_close_dialog();
    ui.set_screen(Screen::Unlock);
}

/// Shows the entries that match the search, sorted by title.
fn show_rows(ui: &AppWindow, app: &Shared) {
    let app = lock(app);
    let rows = app.search(&ui.get_search());
    let rows: Vec<_> = rows
        .into_iter()
        .map(|(index, entry)| Row {
            index: i32::try_from(index).expect("there are fewer entries than that"),
            title: entry.title.as_str().into(),
            username: entry.username.as_str().into(),
        })
        .collect();
    ui.set_entry_count(i32::try_from(app.entries().len()).unwrap_or(i32::MAX));
    ui.set_rows(ModelRc::new(VecModel::from(rows)));
}

fn show_details(ui: &AppWindow, index: i32, details: Details) {
    ui.set_error("".into());
    ui.set_status("".into());
    ui.set_selected(index);
    ui.set_saved_details(details.clone());
    ui.set_details(details);
    ui.set_editing(true);
}

fn hide_details(ui: &AppWindow) {
    show_details(ui, -1, Details::default());
    ui.set_editing(false);
}

fn details(entry: &Entry) -> Details {
    Details {
        title: entry.title.as_str().into(),
        username: entry.username.as_str().into(),
        password: entry.password.as_str().into(),
        website: entry.website.as_str().into(),
        notes: entry.notes.as_str().into(),
    }
}

fn secret(text: SharedString) -> Zeroizing<String> {
    Zeroizing::new(text.into())
}

/// Turns an error with its causes into a sentence.
fn sentence(error: &anyhow::Error) -> SharedString {
    let message = format!("{error:#}.");
    let mut chars = message.chars();
    let first = chars.next().into_iter().flat_map(char::to_uppercase);
    first.chain(chars).collect::<String>().into()
}
