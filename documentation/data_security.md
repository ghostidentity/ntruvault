# Data security

This page explains how the vault protects your passwords, and where that protection ends.

## In short

- Everything you enter is encrypted, including titles, user names, websites and notes.
- You need three things to open the vault: the vault file, the key file and the master password.
- Without the key file, a stolen vault file is useless, even if the password is weak.
- Without the master password, a stolen key file is useless, because it is encrypted with it.
- The master password is never saved.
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

The encrypted keys are in the key file, `vault.key`. The vault file, `vault.bin`, contains the
encrypted entries, the locked AES key and the signature, but none of the secret keys.

| An attacker who has | Can they read your passwords? |
|---|---|
| Only `vault.bin` | No. They would have to break NTRU+ or AES-256, and there is no password to guess. |
| Only `vault.key` | No. The keys in it are encrypted, and it contains none of your passwords. |
| `vault.key` and the master password | No. They can unlock the keys, but have no vault to open with them. |
| `vault.bin` and the master password | No. The password only unlocks the key file, which they don't have. |
| Both files | Only if they guess the master password. |
| Both files and the master password | Yes. |

So keep the key file in another place than the vault. If someone gets both files, a strong master
password is what still protects you.

### What if someone finds the key file?

They can't use it without your master password. The key file has no readable keys in it, only an
encrypted copy, and every guess at the password takes 256 MB of memory. Guessing a strong password
is not realistic, but a weak one can be found.

If you lose the key file or think that somebody copied it, take your backup of it and change the
master password. This creates new keys, and the lost key file doesn't fit the vault any more. Older
copies of `vault.bin` still open with it and the old password, so delete those.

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
1. Argon2id  turns the master password into a key, which decrypts the secret keys in the key file
2. ML-DSA    checks the signature, and stops here if it is not valid
3. NTRU+     recovers the AES key from the locked copy
4. AES       decrypts the entries
```

The signature is always checked before the entries are decrypted. Nobody can create a valid one
without your key file and your master password, because the key for signing is in the key file and
encrypted with the password.

## When you change the master password

The vault also gets new secret keys. Someone who has old copies of the files and knows the old
password can therefore not read what you save later. The same happens when you add a key file to a
vault from version 0.2.0.

Both files have to change. The program does this in an order that leaves you with matching files even
if the computer crashes in between.

## While the program is running

- The vault locks itself after 5 minutes without activity. If you were changing an entry, the program
  saves what you had typed so far.
- The key file is only needed to unlock the vault and to change the master password. Removing the USB
  stick does not lock the vault.
- Copied passwords are removed from the clipboard after 30 seconds, and when you close the program.
  The program also asks the system to keep them out of the clipboard history.
- The keys are in memory while the vault is unlocked, and are erased when it locks.
- On Linux and macOS, the program creates both files so that only your user account can read them. On
  Windows, that depends on the folder. Most USB sticks have no such protection, so anyone who has the
  stick can copy the key file.

## Is it safe against quantum computers?

It is designed to be. Large quantum computers would break older methods such as RSA and elliptic
curves. The vault uses NTRU+ and ML-DSA instead, and no such attack is known against them. AES-256
is also considered strong enough.

NTRU+ is newer than ML-KEM, the method that NIST chose for the same job, and fewer experts have
studied it.

This doesn't replace a good master password. Whoever has your files and the master password can open
the vault, with or without a quantum computer.

## What it does not protect against

- **A weak master password.** It is all that protects you if both files are stolen, or if your vault
  is from version 0.2.0 and has no key file. The program only asks for 8 characters. It does not
  notice if they are easy to guess.
- **Keeping both files in the same place.** Whoever copies one then also has the other. The program
  does not warn you about this.
- **Malware on your computer.** It could record the master password, or read the vault while it is
  unlocked.
- **Old copies of the files.** They still open with the key file and the password from that time.
- **Replacing the file with an older copy.** An old copy of your own vault has a valid signature, so
  the program can't tell that it is not the latest one.
- **Traces in memory.** The window keeps its own copies of what it shows, and the system can move
  memory to the disk, for example during hibernation. If you lock the vault while the program is
  still changing the password, the keys stay in memory until the next automatic lock.
- **Losing the vault file, the key file or the master password.** Nobody can recover your passwords
  then, so keep backups.

## Not audited

No independent expert has checked this code. The NTRU+ part is a port of the
[official reference code](https://github.com/ntruplus/ntruplus). It reproduced all 100 official test
vectors for NTRU+1152, which shows that its results are correct. It is not hardened against side
channels, which are attacks that measure things such as how long a calculation takes.
