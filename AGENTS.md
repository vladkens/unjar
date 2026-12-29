# unjar

A command line and a Rust library that read the cookies of the browsers on this machine and export them as cookies.txt, JSON or a `Cookie:` header, on macOS, Linux and Windows. Agents carry out each change end to end by following this file.

Each fact has one source, which this file points to: what unjar does is `readme.md` and `unjar --help`, the library's API its rustdoc, dependencies `Cargo.toml`, checks the `Makefile`, CI and releases `.github/workflows/main.yml`.

## Scope

- unjar only reads: it never writes to a browser's profile, and a database the browser locks is read from a temporary copy.
- It asks for a key the way the browser does, and the system asks the person: the Keychain on macOS, GNOME Keyring or KWallet on Linux, DPAPI on Windows. It never works around a protection: no App-Bound Encryption bypass, elevation or injection.
- A cookie that can't be decrypted is an error with its reason, never an empty value.
- A cookie's value or a key never goes into an error, a log, a test or a pull request.
- The library builds without the command line (`--no-default-features`), prints nothing and shows no dependency's type in its API.
- Prefer a small own routine to a dependency. Change dependencies only with `cargo add` / `cargo remove` / `cargo upgrade`, never by hand. `cargo install unjar` needs no system library on any of the three systems.

## Code

- Start every `.rs` file with the line `// Copyright (c) vladkens | MIT License | https://github.com/vladkens/unjar`, then a `//!` doc whose first sentence says what the file does.
- A file per cookie store (`chromium.rs`, `firefox.rs`, `safari.rs`); where the browsers keep their profiles is `browser.rs`.
- Comment only what the code can't say, in one line: a platform quirk, a format, a link to its source. Write code that reads like the code around it.
- Every `unsafe` block has a `// SAFETY:` line.

## Tests

- `make check` (format; clippy and rustdoc with warnings denied, the library alone too; the rules of the `code-as-me-rs` skill where it is installed) and `make test` run before every commit. CI runs both on macOS, clippy and the tests on Linux and Windows.
- Unit-test what breaks silently: finding and choosing profiles, the binary formats, decryption with a made-up key. Tests use temporary folders, never a real profile or keyring.
- The proof of a change to a browser or a system is that browser there, in a VM: a cookie set by httpbin.org, the browser closed, the cookie read. Only then does its cell in the readme's table become ✅.

## Workflow

- Every change reaches `main` through a pull request; the person reviews and squash-merges it. `make prepare` rewrites files: not a check.
- Make each commit one meaningful change a person can check: one short line, no body, docs updated in the same commit.
- Ask the person only when what unjar does must change, a dependency is needed, or the request is ambiguous. Otherwise decide and say so in your report.
- Release: a PR titled `release: vX.Y.Z` from its first push, with `Cargo.toml`'s version and its `changelog.md` section; `changelog.md` changes in no other PR, and a release PR changes no workflow, as CI couldn't tag it. Merged, CI tags it and publishes the crate and the binaries.
- CI runners are `macos-latest` and the like, never pinned.
- Keep docs to `readme.md`, `unjar --help`, the rustdoc and this file. No progress journals, run logs or disclaimer paragraphs.
