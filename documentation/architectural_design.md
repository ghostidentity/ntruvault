# Architectural design

This page is for developers who want to understand or change the code. For the reasons behind the
cryptography, see [Data security](data_security.md).

## Overview

The program is written in Rust, and its window in [Slint](https://slint.dev/). The code is split
into layers:

```
ui/                    what the window looks like
 │
src/gui/               reacts to the user, and holds the unlocked vault
 ├──► src/services/      cryptography and the vault, without any file access
 │     └──► src/models/    data types and sizes
 └──► src/repositories/  reads and writes the vault file and the key file
```

Services and repositories don't know each other. Only `gui` uses both.

| Folder | Important files |
|---|---|
| [ui](../ui) | `app.slint` is the window, and `theme.slint` contains the colors |
| [src/gui](../src/gui) | `mod.rs` connects the window, `app.rs` holds the state, `clipboard.rs` copies and removes passwords |
| [src/services](../src/services) | `vault.rs` opens and creates vaults, `envelope.rs` encrypts and signs, `key_protection.rs` handles the master password, `kem.rs` is NTRU+, `signature.rs` is ML-DSA |
| [src/repositories](../src/repositories) | `stored_file.rs` is the vault file or the key file, `files.rs` writes files safely, `key_location.rs` remembers where the key file is |
| [src/models](../src/models) | `keys.rs` contains the key types, `params.rs` their sizes |
| [proto](../proto) | `ntruplus.proto` defines the file format |

## What happens when you save an entry

1. `gui/mod.rs` takes the text from the window.
2. `gui/app.rs` changes the entry in the unlocked vault.
3. `services/vault.rs` turns the vault into bytes. `services/envelope.rs` encrypts and signs them.
4. `repositories/stored_file.rs` checks that no other program changed the file, and replaces it.

If a step fails, the entry goes back to what it was before, and the window shows the error.

## The files

`vault.bin` and `vault.key` are Protocol Buffers messages, defined in
[ntruplus.proto](../proto/ntruplus.proto):

```
VaultFile (vault.bin)
 ├── keys: ProtectedKeys       only in vaults from version 0.2.0 that have no key file
 │    ├── version
 │    ├── salt               16 bytes, for Argon2id
 │    └── encrypted_keys     the secret keys of NTRU+ and ML-DSA, encrypted with AES
 └── vault: SignedEnvelope
      ├── envelope
      │    ├── version
      │    ├── encapsulated_key   1,728 bytes, the locked AES key
      │    └── encrypted_data     all entries, encrypted with AES
      └── signature          4,627 bytes, covers the whole envelope

KeyFile (vault.key)
 └── keys: ProtectedKeys       the same as above
```

> [!IMPORTANT]
> Changing this format, or the Argon2id settings in `key_protection.rs`, makes existing vaults
> unreadable. The tests that end with `format_is_unchanged` fail if that happens. A new format
> needs a new `version`, and code that can still read the old one.

## Design decisions

- **Decrypting requires a valid signature.** `envelope::verify` returns a `VerifiedEnvelope`, and
  only that type can be decrypted. Code that skips the check doesn't compile.
- **A crash can't destroy the vault.** A new version is first written to `vault.bin.new`, and then
  replaces the old file in one step.
- **Two files change together.** Changing the password replaces both files. The new key file is first
  written to `vault.key.new`, then the vault file is replaced, then the key file. If the program
  stops in between, unlocking the vault finds the prepared key file and finishes the job.
- **Every new vault has a key file.** Vaults from version 0.2.0 have their keys in `vault.bin`. They
  still open, and get a key file when the user clicks **Add key file**.
- **Files are never overwritten by new ones.** Creating a vault or a key file fails if the file
  already exists.
- **Randomness is passed in.** Functions receive a `RandomSource`, so the tests can use predictable
  values. The program itself always uses the random generator of the operating system.
- **The window doesn't freeze.** Argon2id is slow on purpose, so it runs in a background thread.
- **Secrets are erased.** Keys, entries and passwords are kept in types that clear their memory
  after use. The window's own copies are an exception.

## Libraries

| Library | Used for |
|---|---|
| `slint` | The window |
| `ml-dsa`, `aes-gcm`, `argon2`, `shake` | Cryptography |
| `prost`, `protox` | Protocol Buffers |
| `arboard`, `rfd` | The clipboard and the file dialog |
| `getrandom` | Random numbers from the operating system |
| `subtle`, `zeroize` | Comparing and erasing secrets safely |

NTRU+ is not a library. It is a port of the
[official reference code](https://github.com/ntruplus/ntruplus), in `kem.rs`, `poly.rs`, `ntt.rs`,
`zetas.rs` and `hash.rs`.

## Tests

`cargo test` runs all tests. They check, among other things, that modified files and wrong passwords
are rejected, and that the file format stays the same. `src/gui/window_test.rs` clicks through the
whole window without showing it.

One test uses the real clipboard, so it only runs when you ask for it:

```
cargo test -- --ignored
```

## Publishing a release

1. Change `version` in [Cargo.toml](../Cargo.toml), and run `cargo check` to update `Cargo.lock`.
2. Commit both files and push them.
3. Push a tag with the same version. For version 1.2.3, that is:

   ```
   git tag v1.2.3
   git push origin v1.2.3
   ```

GitHub then runs [release.yml](../.github/workflows/release.yml). It tests and builds the program for
Windows, Linux and macOS, and publishes the files on the releases page.

To try this without publishing, open the **Actions** tab on GitHub, choose **Release**, and select
**Run workflow**. The files are then attached to that run.
