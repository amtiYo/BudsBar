# Security

Please don't open a public issue for a vulnerability. Use [private reporting](https://github.com/megatocha/BudsBar/security/advisories/new) instead. You will get an answer within a week.

Fixes go into the latest version only: the program updates itself.

What is worth a look:

- `update.rs` of [barkit](https://github.com/megatocha/barkit/blob/main/src/update.rs) downloads an exe over HTTPS from GitHub Releases, compares its SHA-256 with the one from the GitHub API, starts it once with `--version` and puts it in place. The hash protects from a damaged file, not from a stolen GitHub account: the exe has no code signature.
- `src/sources` parses bytes that arrive over Bluetooth. Advertisements for AirPods come from any device nearby.
- `src/settings.rs` reads a file that anybody with access to the user's profile can edit.

The program runs with the rights of the user and never asks for administrator rights.
