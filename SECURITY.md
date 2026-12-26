# Security policy

## Reporting a security problem

Please **don't open a public issue** for a security problem. Send an email to
[mark@sysrefiners.com](mailto:mark@sysrefiners.com) instead, so that it can be fixed before attackers
learn about it.

Please include:

- what an attacker could do, and what they need for it, such as the vault file or the key file
- the steps to reproduce the problem
- the version of the program, and your operating system

**Never send your own vault, key file or master password.** Create a new vault with made-up entries
to show the problem.

This is a personal project, so an answer can take some days. Please keep the problem private until a
fixed version is available.

## Supported versions

Only the latest version on the
[releases page](https://github.com/ghostidentity/ntruvault/releases) gets security fixes.

## Known limits

[Data security](documentation/data_security.md#what-it-does-not-protect-against) lists what the vault
does not protect against, such as malware on your computer. You don't need to report these, but ideas
for improving them are welcome as a public issue.
