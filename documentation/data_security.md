# Data security

This page explains how the vault protects your passwords, and where that protection ends.

## In short

- Everything you enter is encrypted, including titles, user names, websites and notes.
- Your master password opens the vault. It is never saved.
- The keys are in a separate key file. Without it, a stolen vault file is useless, even if the
  password is weak.
- The vault is signed. If anyone changes the file, the program refuses to open it.
- Nothing is sent over the internet.

## What each algorithm does

| Algorithm | Its job |
|---|---|
| **Argon2id** | Turns your master password into a key. Every attempt needs 256 MB of memory, which makes guessing slow and expensive. |
| **AES-256-GCM** | Encrypts your entries, and the secret keys of the vault. |
| **NTRU+ KEM 1152** | Creates the AES key for your entries, and locks it so that only the secret key of the vault can recover it. |
| **ML-DSA-87** | Signs the encrypted entries, so that changes are noticed. |

NTRU+ was selected in the Korean post-quantum cryptography competition (KpqC). ML-DSA is a standard
of the US institute NIST (FIPS 204).

## When you create a vault

The program creates two secret keys for it: one for NTRU+ and one for ML-DSA. They are random, and
don't depend on your password. They are saved after they were encrypted with your master password:

```
master password + random salt ──► Argon2id ──► key ──► AES encrypts the two secret keys
```

The salt is a random value that is different for every vault. It stops attackers from preparing
their guesses in advance, and it doesn't need to be secret.

### Where the keys are saved

The encrypted keys are in the key file, `vault.key`. The vault file, `vault.bin`, only contains the
encrypted entries.

| Someone who steals | What they can do |
|---|---|
| Only `vault.bin` | They have to break NTRU+ or AES-256. There is no password to guess. |
| Only `vault.key` | They can try to guess the password, but have nothing to open with it. |
| Both files | They can try to guess the password, and open the vault if they succeed. |

So the key file only helps if you keep it in another place than the vault.

Vaults from version 0.2.0 have the encrypted keys in `vault.bin`, so stealing that file is like
stealing both. Click **Add key file** in the vault to change that.

## When you save

```
1. NTRU+    creates a new AES key, and a locked copy of it
2. AES      encrypts all entries with that key
3. ML-DSA   signs the encrypted entries and the locked copy
```

Every save uses a new AES key. The program never saves the key itself, only the locked copy.

The AES key comes from 144 random bytes, which the program gets from the operating system. It hashes
them with SHAKE256 to get the key. NTRU+ then hides these random bytes in the locked copy, and only
the secret key can get them out again.

## When you unlock

```
1. Argon2id  turns the master password into a key, which decrypts the secret keys
2. ML-DSA    checks the signature, and stops here if it is not valid
3. NTRU+     recovers the AES key from the locked copy
4. AES       decrypts the entries
```

The signature is always checked before the entries are decrypted. Nobody can create a valid one
without your master password, because the key for signing is encrypted with it.

## When you change the master password

The vault also gets new secret keys. Someone who has old copies of the files and knows the old
password can therefore not read what you save later. The same happens when you add a key file to a
vault from version 0.2.0.

Both files have to change. The program does this in an order that leaves you with matching files even
if the computer crashes in between.

## While the program is running

- The vault locks itself after 5 minutes without activity.
- Copied passwords are removed from the clipboard after 30 seconds, and when you close the program.
  The program also asks the system to keep them out of the clipboard history.
- Keys are erased from memory after use.
- On Linux and macOS, only your user account can read the vault file. On Windows, that depends on
  the folder.

## Is it safe against quantum computers?

It is designed to be. Large quantum computers would break older methods such as RSA and elliptic
curves. The vault uses NTRU+ and ML-DSA instead, and no such attack is known against them. AES-256
is also considered strong enough.

This doesn't replace a good master password. Whoever has your files and the master password can open
the vault, with or without a quantum computer.

## What it does not protect against

- **A weak master password.** It is all that protects you if both files are stolen, or if your vault
  is from version 0.2.0 and has no key file.
- **Malware on your computer.** It could record the master password, or read the vault while it is
  unlocked.
- **Old copies of the file.** They still open with the password they had at the time.
- **Replacing the file with an older copy.** An old copy of your own vault has a valid signature, so
  the program can't tell that it is not the latest one.
- **Traces in memory.** The window keeps its own copies of what it shows, and the system can move
  memory to the disk, for example during hibernation.
- **Losing the vault file, the key file or the master password.** Nobody can recover your passwords
  then, so keep backups.

## Not audited

No independent expert has checked this code. The NTRU+ part is a port of the
[official reference code](https://github.com/ntruplus/ntruplus). It reproduced all 100 official test
vectors for NTRU+1152, which shows that its results are correct. It is not hardened against side
channels, which are attacks that measure things such as how long a calculation takes.
