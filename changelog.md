## v0.4.1 – 2026-12-29

### Features

- Added `unjar ls`, the same as `unjar list`

### Improvements

- Improved the help: shorter, in color and within 80 columns, for `unjar list` and `unjar info` too

**Full Changelog**: https://github.com/vladkens/unjar/compare/v0.4.0...v0.4.1

---

## v0.4.0 – 2026-12-29

### Breaking Changes

- Without `--browser`, `unjar` on Windows now reads your default browser instead of Chrome; it falls back to Chrome when that browser isn't supported (#13)

### Features

- Added cookies of Chromium, Brave, Vivaldi, Opera and Helium on Windows; Chrome and Edge, whose cookies only the browser itself can decrypt there, give a clear error (#13)
- Added ready binaries for Linux (x86_64 and arm64) and Windows (x86_64) (#14)
- Added install through Homebrew on Macs with Apple silicon: `brew install vladkens/tap/unjar` (#14)
- Added `unjar info`, the profile an export with the same flags reads, with its browser's version, also as `--json` (#11)
- Added the browser's version to `unjar list` (#11)
- Added `Profile::version()` and `Browser::default_profile()` to the library; `Browser::system_default()` now works on Windows too (#11, #13)

### Fixes

- Fixed `decrypt failed: Padding error` for Chromium-based browsers on Linux: their key is now read from GNOME Keyring or KWallet (#12, by @matawed)
- Fixed "Always Allow" on macOS trusting the system's `security` tool, which any program can run, with the browser's key: it now trusts `unjar` alone, so macOS asks again, and after each update of `unjar`

**Full Changelog**: https://github.com/vladkens/unjar/compare/v0.3.0...v0.4.0

---

## v0.3.0 – 2026-11-18

### Breaking Changes

- Without `--browser`, `unjar` on macOS now reads the default profile of your default browser, the one that opens links, instead of Chrome; it falls back to Chrome when that browser isn't supported, and Linux and Windows still read Chrome (#7)

### Features

- Added `Browser::system_default()`, which returns the system's default browser when unjar supports it (#7)

**Full Changelog**: https://github.com/vladkens/unjar/compare/v0.2.0...v0.3.0

---

## v0.2.0 – 2026-11-02

### Breaking Changes

- Replaced `Browser::ALL` with `Browser::all()`, an iterator over the supported browsers, so new browsers no longer break the API
- `Error::Database` now holds unjar's own `DatabaseError` instead of a rusqlite error, so rusqlite upgrades no longer break unjar's API
- `unjar::Error` no longer converts from rusqlite errors; the message is unchanged and `source()` returns the original rusqlite error

### Features

- Added Vivaldi, Opera, Arc and Helium, with their profiles found for you; Arc is macOS-only (#4)
- Added `HELIUM_CONFIG_HOME` support for finding Helium profiles on Linux (#4)

### Maintenance

- Updated dependencies, including rusqlite 0.41

**Full Changelog**: https://github.com/vladkens/unjar/compare/v0.1.1...v0.2.0

---

## v0.1.1 – 2026-10-21

### Maintenance

- Updated dependencies, including comfy-table 8 and dirs 7

**Full Changelog**: https://github.com/vladkens/unjar/compare/v0.1.0...v0.1.1

---

## v0.1.0 – 2026-08-02

### Features

- Added a CLI and Rust library for reading cookies from local browser profiles.
- Added profile discovery for Chrome, Chromium, Edge, Brave, Firefox, and Safari, including Firefox profile groups and Safari named profiles.
- Added profile selection by browser, profile ID, display name, or path, with case-insensitive partial matching.
- Added domain filtering and exports in Netscape, JSON, and `Cookie` header formats.

**Full Changelog**: https://github.com/vladkens/unjar/commits/v0.1.0
