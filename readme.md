# NTRU+ Vault

A password vault for Windows, Linux and macOS. It keeps all your passwords in one encrypted file
on your own computer, and uses cryptography that is designed to resist quantum computers.

> [!WARNING]
> This is a personal project. Its code has not been audited, so don't rely on it as the only
> place for important passwords.

## Features

- Stores user names, passwords, websites and notes behind one master password.
- Keeps the keys of the vault in a separate key file, for example on a USB stick.
- Encrypts the key file with the master password, so that nobody can use it without the password.
- Finds entries while you type, and generates random passwords.
- Refuses to open a vault file that somebody modified.
- Locks itself after 5 minutes without activity.
- Removes copied passwords from the clipboard after 30 seconds.
- Works offline, without an account or a server.

## Getting started

1. Download the file for your system from the
   [releases page](https://github.com/ghostidentity/ntruvault/releases) and unpack it.
2. Start `ntruplus-vault`, choose a master password, and choose where to save the key file.
3. Click **+** to add your first password.

If your system warns you about the program, see the
[install instructions](documentation/install_instruction.md).

**Keep backups of `vault.bin` and the key file, and don't forget the master password.** You need all
of them to open your vault, and nobody can recover them for you.

## Documentation

| Document | What you find there |
|---|---|
| [Install instructions](documentation/install_instruction.md) | Installing, updating, backups, and building the program yourself |
| [Data security](documentation/data_security.md) | How your passwords are protected, and what the vault can't protect against |
| [Architectural design](documentation/architectural_design.md) | How the code is organized, the file format, and how to publish a release |

## Reporting a security problem

Please don't open a public issue. The
[security policy](https://github.com/ghostidentity/ntruvault/security/policy) explains how to report
it privately.

## Author

Created by **Mark Tagab**.

NTRU+ was designed by the [NTRU+ team](https://www.ntruplus.org/), who are not involved in this
project.

## License

This project is available under the [MIT license](LICENSE). It contains code based on the NTRU+
reference code, which has [its own MIT license](LICENSE-NTRUPLUS). The window is made with
[Slint](https://slint.dev), which is used under its
[royalty-free license](https://github.com/slint-ui/slint/blob/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md).

<a href="https://slint.dev"><img src="https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png" alt="Made with Slint" width="150"></a>
