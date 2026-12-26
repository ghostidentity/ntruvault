//! A password vault, protected by NTRU+, ML-DSA, AES-256-GCM and Argon2id.
//!
//! The vault file is `vault.bin` in the folder of the program, or the file that is given
//! as an argument.

#![windows_subsystem = "windows"]

mod gui;
mod models;
mod repositories;
mod services;

use std::{env, path::PathBuf};

use anyhow::{Context, Result};

fn main() -> Result<()> {
    gui::run(vault_path()?)
}

fn vault_path() -> Result<PathBuf> {
    if let Some(path) = env::args_os().nth(1) {
        return Ok(path.into());
    }
    let program = env::current_exe().context("cannot find the folder of the program")?;
    Ok(program.with_file_name("vault.bin"))
}
