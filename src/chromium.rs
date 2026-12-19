use std::path::Path;

use crate::browser::Browser;
use crate::cookie::Cookie;
use crate::{Error, Result};

/// Read cookies from a chromium-family `Cookies` database (Chrome, Edge, Brave, ...).
///
/// Values are encrypted; the key is derived per platform and per browser (see [`decrypt`]).
pub(crate) fn read(path: &Path, browser: Browser) -> Result<Vec<Cookie>> {
  let db = crate::sqlite::open(path)?;
  let conn = &db.conn;

  let keys = decrypt::keys(browser, path)?;

  let qs = "SELECT host_key, name, value, encrypted_value, path, expires_utc, is_secure, \
            is_httponly FROM cookies";
  let mut stmt = conn.prepare(qs).map_err(Error::database)?;

  let rows = stmt
    .query_map([], |row| {
      Ok((
        row.get::<_, String>(0)?,  // host_key
        row.get::<_, String>(1)?,  // name
        row.get::<_, String>(2)?,  // value (plaintext, usually empty)
        row.get::<_, Vec<u8>>(3)?, // encrypted_value
        row.get::<_, String>(4)?,  // path
        row.get::<_, i64>(5)?,     // expires_utc
        row.get::<_, i64>(6)? != 0,
        row.get::<_, i64>(7)? != 0,
      ))
    })
    .map_err(Error::database)?;

  let mut out = Vec::new();
  for row in rows {
    let (domain, name, plain, enc, path, expires_utc, secure, http_only) =
      row.map_err(Error::database)?;
    let value = if !plain.is_empty() { plain } else { decrypt::value(&keys, &domain, &enc)? };
    out.push(Cookie {
      domain,
      name,
      value,
      path,
      expires: chrome_epoch(expires_utc),
      secure,
      http_only,
    });
  }

  Ok(out)
}

/// Convert a chromium timestamp (microseconds since 1601-01-01) to unix seconds.
fn chrome_epoch(us: i64) -> i64 {
  if us == 0 {
    return 0;
  }

  (us - 11_644_473_600_000_000) / 1_000_000
}

mod decrypt {
  use std::path::Path;

  use crate::Result;
  use crate::browser::Browser;

  /// A profile's keys, picked by each value's version prefix: `v10`, and on Linux `v11`, whose key
  /// comes from the Secret Service at the first `v11` value, so a `v10` profile never asks for it.
  pub(super) struct Keys {
    browser: Browser,
    /// On Windows an error, kept for the first `v10` value, when `Local State` has no usable key.
    v10: std::result::Result<Vec<u8>, String>,
    v11: std::cell::OnceCell<std::result::Result<Vec<u8>, String>>,
  }

  impl Keys {
    fn get(&self, version: &[u8]) -> Result<&[u8]> {
      match version {
        b"v10" => self.v10.as_deref().map_err(|e| e.as_str().into()),
        b"v11" => {
          self.v11.get_or_init(|| v11_key(self.browser)).as_deref().map_err(|e| e.as_str().into())
        }
        b"v20" => Err(
          format!(
            "{}: its cookies use App-Bound Encryption, which only the browser itself can decrypt",
            self.browser
          )
          .into(),
        ),
        _ => Err(
          format!(
            "{}: unknown cookie encryption '{}'",
            self.browser,
            String::from_utf8_lossy(version).escape_debug()
          )
          .into(),
        ),
      }
    }
  }

  /// macOS Keychain entry (account, service) that holds a browser's Safe Storage key.
  #[cfg(target_os = "macos")]
  fn keychain_entry(browser: Browser) -> Result<(&'static str, &'static str)> {
    Ok(match browser {
      Browser::Chrome => ("Chrome", "Chrome Safe Storage"),
      Browser::Chromium => ("Chromium", "Chromium Safe Storage"),
      Browser::Edge => ("Microsoft Edge", "Microsoft Edge Safe Storage"),
      Browser::Brave => ("Brave", "Brave Safe Storage"),
      Browser::Vivaldi => ("Vivaldi", "Vivaldi Safe Storage"),
      Browser::Opera => ("Opera", "Opera Safe Storage"),
      Browser::Arc => ("Arc", "Arc Safe Storage"),
      // Helium renames the Keychain item: https://github.com/imputnet/helium-macos/blob/main/patches/helium/macos/change-keychain-name.patch
      Browser::Helium => ("Helium", "Helium Storage Key"),
      other => return Err(format!("{other}: no chromium Keychain entry").into()),
    })
  }

  /// Read the browser's AES key from the macOS Keychain and stretch it via PBKDF2.
  #[cfg(target_os = "macos")]
  pub(super) fn keys(browser: Browser, _db: &Path) -> Result<Keys> {
    use std::process::Command;

    let (account, service) = keychain_entry(browser)?;
    let out = Command::new("security")
      .args(["find-generic-password", "-w", "-a", account, "-s", service])
      .output()?;
    if !out.status.success() {
      return Err(format!("could not read '{service}' key from Keychain").into());
    }

    let password = String::from_utf8(out.stdout)?.trim().to_string();
    Ok(Keys { browser, v10: Ok(derive(password.as_bytes(), 1003)), v11: Default::default() })
  }

  /// macOS and Windows write only `v10`.
  #[cfg(any(target_os = "macos", target_os = "windows"))]
  fn v11_key(browser: Browser) -> std::result::Result<Vec<u8>, String> {
    Err(format!("{browser}: unknown cookie encryption 'v11'"))
  }

  /// Linux `v10` uses the well-known fallback password `peanuts` for all chromium browsers.
  #[cfg(target_os = "linux")]
  pub(super) fn keys(browser: Browser, _db: &Path) -> Result<Keys> {
    Ok(Keys { browser, v10: Ok(derive(b"peanuts", 1)), v11: Default::default() })
  }

  /// The browser's Safe Storage item in the Secret Service: its `application` attribute in GNOME
  /// Keyring, its `server` and `user` in KWallet, which has the folder and the entry there. Chrome
  /// and Vivaldi share Chrome's, and browsers built without their own branding share Chromium's.
  #[cfg(target_os = "linux")]
  fn keyring_item(browser: Browser) -> (&'static str, &'static str, &'static str) {
    match browser {
      Browser::Chrome | Browser::Vivaldi => ("chrome", "Chrome Keys", "Chrome Safe Storage"),
      Browser::Brave => ("brave", "Brave Keys", "Brave Safe Storage"),
      _ => ("chromium", "Chromium Keys", "Chromium Safe Storage"),
    }
  }

  /// Read the browser's Safe Storage password from the Secret Service (GNOME Keyring or KWallet),
  /// unlocking the keyring if it's locked, as the browser does.
  #[cfg(target_os = "linux")]
  fn v11_key(browser: Browser) -> std::result::Result<Vec<u8>, String> {
    use secret_service::EncryptionType;
    use secret_service::blocking::SecretService;

    let (application, server, user) = keyring_item(browser);
    let fail = |reason: &dyn std::fmt::Display| {
      format!("{browser}: its v11 cookies need '{user}' from the Secret Service: {reason}")
    };

    let service = SecretService::connect(EncryptionType::Dh).map_err(|e| fail(&e))?;
    let queries: [&[_]; 2] =
      [&[("application", application)], &[("server", server), ("user", user)]];
    let mut item = None;
    for query in queries {
      let found = service.search_items(query.iter().copied().collect()).map_err(|e| fail(&e))?;
      item = item.or(found.unlocked.into_iter().chain(found.locked).next());
    }

    let item = item.ok_or_else(|| fail(&"not found"))?;
    item.unlock().map_err(|e| fail(&e))?;
    let password = item.get_secret().map_err(|e| fail(&e))?;
    Ok(derive(&password, 1))
  }

  /// Chromium on Windows keeps its AES-256 key in the user-data directory's `Local State`, as
  /// `os_crypt.encrypted_key`: `DPAPI` and the key protected for the signed-in user.
  #[cfg(target_os = "windows")]
  pub(super) fn keys(browser: Browser, db: &Path) -> Result<Keys> {
    Ok(Keys { browser, v10: v10_key(browser, db), v11: Default::default() })
  }

  #[cfg(target_os = "windows")]
  fn v10_key(browser: Browser, db: &Path) -> std::result::Result<Vec<u8>, String> {
    use base64::Engine;

    let state = db
      .ancestors()
      .skip(1)
      .map(|dir| dir.join("Local State"))
      .find(|path| path.is_file())
      .ok_or_else(|| format!("{browser}: Local State not found above {}", db.display()))?;
    let state: serde_json::Value = std::fs::read_to_string(&state)
      .map_err(|e| e.to_string())
      .and_then(|state| serde_json::from_str(&state).map_err(|e| e.to_string()))
      .map_err(|e| format!("{}: {e}", state.display()))?;

    let key = state
      .pointer("/os_crypt/encrypted_key")
      .and_then(serde_json::Value::as_str)
      .and_then(|key| base64::engine::general_purpose::STANDARD.decode(key).ok())
      .ok_or_else(|| format!("{browser}: no cookie key in Local State"))?;
    let key = key.strip_prefix(b"DPAPI").ok_or_else(|| format!("{browser}: unknown cookie key"))?;
    dpapi(key).map_err(|e| format!("{browser}: cannot unprotect the cookie key: {e}"))
  }

  /// Unprotect data that DPAPI protected for the signed-in user.
  #[cfg(target_os = "windows")]
  fn dpapi(data: &[u8]) -> std::io::Result<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CryptUnprotectData};

    let len = u32::try_from(data.len()).map_err(std::io::Error::other)?;
    let input = CRYPT_INTEGER_BLOB { cbData: len, pbData: data.as_ptr().cast_mut() };
    let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    // SAFETY: `input` points to `data`, which DPAPI only reads; `output` is filled by the call.
    let ok = unsafe {
      CryptUnprotectData(
        &input,
        std::ptr::null_mut(),
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        0,
        &mut output,
      )
    };
    if ok == 0 {
      return Err(std::io::Error::last_os_error());
    }

    // SAFETY: on success `output` holds `cbData` bytes the call allocated, ours to free.
    let out = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    // SAFETY: `pbData` came from LocalAlloc in the call above and isn't used after this.
    unsafe { LocalFree(output.pbData.cast()) };
    Ok(out)
  }

  #[cfg(any(target_os = "macos", target_os = "linux"))]
  fn derive(password: &[u8], rounds: u32) -> Vec<u8> {
    let mut key = [0u8; 16];
    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password, b"saltysalt", rounds, &mut key);
    key.to_vec()
  }

  /// Decrypt an `encrypted_value` blob using AES-128-CBC with the key for its version prefix.
  #[cfg(any(target_os = "macos", target_os = "linux"))]
  pub(super) fn value(keys: &Keys, domain: &str, enc: &[u8]) -> Result<String> {
    use cbc::cipher::{BlockModeDecrypt, KeyIvInit, block_padding::Pkcs7};
    type Aes128CbcDec = cbc::Decryptor<aes::Aes128>;

    if enc.len() < 3 {
      return Ok(String::new());
    }

    let (version, ct) = enc.split_at(3);
    let iv = [0x20u8; 16];
    let pt = Aes128CbcDec::new_from_slices(keys.get(version)?, &iv)
      .map_err(|e| format!("cipher init failed: {e}"))?
      .decrypt_padded_vec::<Pkcs7>(ct)
      .map_err(|e| format!("decrypt failed: {e}"))?;

    Ok(String::from_utf8_lossy(strip_domain_hash(domain, &pt)).into_owned())
  }

  /// Newer Chromium prepends `SHA256(host_key)` (32 bytes) to the plaintext to
  /// bind a cookie to its domain. Strip it when present, leave older values as-is.
  fn strip_domain_hash<'a>(domain: &str, pt: &'a [u8]) -> &'a [u8] {
    use sha2::{Digest, Sha256};

    if pt.len() >= 32 && pt[..32] == Sha256::digest(domain.as_bytes())[..] { &pt[32..] } else { pt }
  }

  /// Decrypt an `encrypted_value` blob: AES-256-GCM after the version prefix and a 12-byte nonce,
  /// or a whole DPAPI blob from before Chromium 80.
  #[cfg(target_os = "windows")]
  pub(super) fn value(keys: &Keys, domain: &str, enc: &[u8]) -> Result<String> {
    use aes_gcm::aead::{Aead, KeyInit};

    if enc.starts_with(&[1, 0, 0, 0]) {
      let pt = dpapi(enc).map_err(|e| format!("decrypt failed: {e}"))?;
      return Ok(String::from_utf8_lossy(&pt).into_owned());
    }

    if enc.len() < 3 {
      return Ok(String::new());
    }

    let (version, rest) = enc.split_at(3);
    let key = keys.get(version)?;
    let (nonce, ct) = rest.split_at_checked(12).ok_or("decrypt failed: value too short")?;
    let pt = aes_gcm::Aes256Gcm::new_from_slice(key)
      .map_err(|e| format!("cipher init failed: {e}"))?
      .decrypt(nonce.try_into().map_err(|_| "decrypt failed: bad nonce")?, ct)
      .map_err(|e| format!("decrypt failed: {e}"))?;

    Ok(String::from_utf8_lossy(strip_domain_hash(domain, &pt)).into_owned())
  }

  #[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
  mod tests {
    use cbc::cipher::{BlockModeEncrypt, KeyIvInit, block_padding::Pkcs7};

    use super::*;

    fn keys(v11: std::result::Result<Vec<u8>, String>) -> Keys {
      Keys { browser: Browser::Chrome, v10: Ok(derive(b"peanuts", 1)), v11: v11.into() }
    }

    /// Encrypt a value as Chromium does: a version prefix, then AES-128-CBC with a blank IV.
    fn encrypt(version: &[u8; 3], key: &[u8], plain: &[u8]) -> Vec<u8> {
      type Aes128CbcEnc = cbc::Encryptor<aes::Aes128>;

      let iv = [0x20u8; 16];
      let ct = Aes128CbcEnc::new_from_slices(key, &iv).unwrap().encrypt_padded_vec::<Pkcs7>(plain);
      [version.as_slice(), &ct].concat()
    }

    #[test]
    fn picks_the_key_by_version() {
      let v11 = derive(b"keyring-password", 1);
      let keys = keys(Ok(v11.clone()));

      let enc = encrypt(b"v10", &derive(b"peanuts", 1), b"old");
      assert_eq!(value(&keys, "example.com", &enc).unwrap(), "old");

      let enc = encrypt(b"v11", &v11, b"session-token");
      assert_eq!(value(&keys, "example.com", &enc).unwrap(), "session-token");
    }

    #[test]
    fn strips_the_domain_hash() {
      use sha2::Digest;

      let v11 = derive(b"keyring-password", 1);
      let plain = [sha2::Sha256::digest(b"example.com").as_slice(), b"session-token"].concat();
      let enc = encrypt(b"v11", &v11, &plain);
      assert_eq!(value(&keys(Ok(v11)), "example.com", &enc).unwrap(), "session-token");
    }

    #[test]
    fn fails_without_the_v11_key() {
      let enc = encrypt(b"v11", &derive(b"keyring-password", 1), b"session-token");
      let error = value(&keys(Err("no Secret Service".into())), "example.com", &enc).unwrap_err();
      assert_eq!(error.to_string(), "no Secret Service");

      let error = value(&keys(Err(String::new())), "example.com", b"v99whatever").unwrap_err();
      assert!(error.to_string().contains("unknown cookie encryption 'v99'"));

      let error = value(&keys(Err(String::new())), "example.com", b"v20whatever").unwrap_err();
      assert!(error.to_string().contains("App-Bound Encryption"));
    }

    #[test]
    fn fails_at_the_first_value_without_the_v10_key() {
      let keys = Keys { v10: Err("no Local State".into()), ..keys(Err(String::new())) };
      assert_eq!(value(&keys, "example.com", b"v1").unwrap(), "");
      let error = value(&keys, "example.com", b"v10whatever").unwrap_err();
      assert_eq!(error.to_string(), "no Local State");
    }

    #[test]
    fn short_blob_decodes_as_empty() {
      assert_eq!(value(&keys(Err(String::new())), "example.com", b"v1").unwrap(), "");
    }
  }
}
