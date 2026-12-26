# Install instructions

The program doesn't need an installer. You unpack it into a folder and start it.

## 1. Download

Open the [releases page](https://github.com/ghostidentity/ntruvault/releases) and download the file
for your system:

| System | File name ends with |
|---|---|
| Windows (64-bit) | `windows-x64.zip` |
| Linux (64-bit, Intel or AMD) | `linux-x64.tar.gz` |
| macOS (Apple or Intel processor) | `macos-universal.tar.gz` |

Unpack it into a folder that you can write to, because the vault is saved next to the program. On
Windows, don't use `C:\Program Files`.

## 2. Start it for the first time

The program is not signed, so your system may warn you or refuse to start it.

**Windows:** double-click `ntruplus-vault.exe`. If a warning appears, select **More info**, then
**Run anyway**.

**macOS:** open a terminal in the unpacked folder and run:

```
xattr -d com.apple.quarantine ntruplus-vault
./ntruplus-vault
```

**Linux:** open a terminal in the unpacked folder and run:

```
./ntruplus-vault
```

It needs a desktop, the Fontconfig library, which most desktops already include, and a system at
least as new as Ubuntu 22.04.

## 3. Create your vault

1. Choose a master password with at least 8 characters, and enter it twice. Four or more random words
   are a good choice, because they are hard to guess and easy to remember.
2. Click **Choose** and save the key file, `vault.key`, in another place than the vault, such as on a
   USB stick. You can also type the location.
3. Click **Create vault**, and make a backup of the key file.

To unlock the vault, you need the key file and the master password. One of them is not enough.

> [!IMPORTANT]
> If you lose the key file or forget the master password, your passwords are lost. There is no way
> to reset them.

## Your files

| File | Content | Where to keep it |
|---|---|---|
| `vault.bin` | All your passwords, encrypted | In the same folder as the program |
| `vault.key` | The keys of the vault, encrypted with the master password | In another place, such as on a USB stick |
| `vault.keypath` | Only the location of the key file, so that you don't have to choose it every time | Next to `vault.bin`. You can delete it at any time. |

- **Back up both files,** but not in the same place. Copy `vault.bin` again after you change
  something, and `vault.key` after you change the master password.
- **Use a USB stick:** you only need it to unlock the vault and to change the master password. If the
  program doesn't find the key file, the stick may have another drive letter. Click **Choose** and
  select the file again.
- **If you lose the key file,** nobody can use it without your master password. Take your backup of
  it, and change the master password to get a new key file.
- **Move to another computer:** install the program there, and copy `vault.bin` into its folder.
  Choose the key file when you unlock the vault.
- **Vaults from version 0.2.0** have no key file, and still open with only the master password. To
  add one, click **Add key file** in the vault. Then delete older copies of `vault.bin`, because
  they still open without the key file.
- **Keep the vault somewhere else:** pass the path of the file when you start the program:

  ```
  ntruplus-vault path/to/vault.bin
  ```

## Update

1. Close the program.
2. Make a backup of `vault.bin`, and of `vault.key` if you have one.
3. Replace only the program with the new version, and keep `vault.bin`.

## Uninstall

Delete the folder of the program. This also deletes `vault.bin`, so copy it first if you still need
your passwords. The key file stays where you saved it.

## Build it yourself

You need [Rust](https://rustup.rs/), and depending on your system:

- **Windows:** the Microsoft C++ Build Tools. The Rust installer offers to install them.
- **macOS:** the Xcode command line tools (`xcode-select --install`).
- **Linux:** a C compiler, `pkg-config` and the development files of Fontconfig. On Debian and
  Ubuntu, run `sudo apt install build-essential pkg-config libfontconfig-dev`.

Then run this in the folder of the project:

```
cargo test
cargo build --release
```

The second command takes several minutes. The program is then in `target/release`. **Copy it to
another folder before you use it.** Otherwise your vault is saved in `target`, and `cargo clean`
deletes everything in there.

On Windows, you can also run `make`. It runs the tests and puts the program into `dist/windows`.
