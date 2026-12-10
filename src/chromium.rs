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

  let keys = decrypt::key(browser)?;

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
  use crate::Result;
  use crate::browser::Browser;

  /// The two AES keys a chromium profile's cookies may be encrypted with: `v10` cookies use a
  /// fixed, well-known password, while `v11` ones use the browser's real OS-protected password.
  /// A single profile can contain a mix of both (e.g. cookies set before the OS-backed password
  /// existed, or before it was reachable), so both are kept and picked per-cookie by its prefix.
  pub(super) struct Keys {
    v10: Vec<u8>,
    v11: Option<Vec<u8>>,
  }

  impl Keys {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn new(v10: Vec<u8>, v11: Option<Vec<u8>>) -> Self {
      Self { v10, v11 }
    }

    fn for_prefix(&self, prefix: &[u8]) -> Option<&[u8]> {
      match prefix {
        b"v10" => Some(&self.v10),
        b"v11" => self.v11.as_deref(),
        _ => None,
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

  /// Read the browser's AES key from the macOS Keychain and stretch it via PBKDF2. macOS never
  /// falls back to the well-known `v10` password, so both prefixes use the same key.
  #[cfg(target_os = "macos")]
  pub(super) fn key(browser: Browser) -> Result<Keys> {
    use std::process::Command;

    let (account, service) = keychain_entry(browser)?;
    let out = Command::new("security")
      .args(["find-generic-password", "-w", "-a", account, "-s", service])
      .output()?;
    if !out.status.success() {
      return Err(format!("could not read '{service}' key from Keychain").into());
    }

    let password = String::from_utf8(out.stdout)?.trim().to_string();
    let key = derive(password.as_bytes(), 1003);
    Ok(Keys::new(key.clone(), Some(key)))
  }

  /// Linux `v10` cookies use the well-known fallback password `peanuts`; `v11` cookies use the
  /// browser's real Safe Storage password, read from the Secret Service (gnome-keyring, KWallet,
  /// ...) when available. A profile can hold both kinds of cookie at once.
  #[cfg(target_os = "linux")]
  pub(super) fn key(browser: Browser) -> Result<Keys> {
    let v11 = linux_keyring_password(browser).map(|password| derive(password.as_bytes(), 1));
    Ok(Keys::new(derive(b"peanuts", 1), v11))
  }

  /// The Secret Service item attribute Chromium tags its Safe Storage password with. Several
  /// products share another product's entry instead of creating their own; this mirrors the
  /// mapping reverse-engineered by other cookie-reading tools (e.g. browser_cookie3).
  #[cfg(target_os = "linux")]
  fn keyring_application(browser: Browser) -> &'static str {
    match browser {
      Browser::Chrome | Browser::Arc | Browser::Vivaldi => "chrome",
      Browser::Brave => "brave",
      // Chromium, Edge and Opera use plain "chromium" branding for OSCrypt on Linux.
      _ => "chromium",
    }
  }

  /// Look up a browser's Safe Storage password in the freedesktop Secret Service (gnome-keyring,
  /// KWallet, ...). Returns `None` if the service is unavailable or no matching item exists, so
  /// callers can fall back to treating every cookie as `v10`.
  #[cfg(target_os = "linux")]
  fn linux_keyring_password(browser: Browser) -> Option<String> {
    use dbus_secret_service::{EncryptionType, SecretService};
    use std::collections::HashMap;

    let app = keyring_application(browser);
    let ss = SecretService::connect(EncryptionType::Dh).ok()?;

    for schema in ["chrome_libsecret_os_crypt_password_v2", "chrome_libsecret_os_crypt_password_v1"]
    {
      let attrs = HashMap::from([("application", app), ("xdg:schema", schema)]);
      let found = ss.search_items(attrs).ok()?;
      let item = found.unlocked.first().or_else(|| found.locked.first());
      if let Some(item) = item {
        item.ensure_unlocked().ok()?;
        if let Ok(secret) = item.get_secret() {
          return String::from_utf8(secret).ok();
        }
      }
    }

    None
  }

  #[cfg(target_os = "windows")]
  pub(super) fn key(_browser: Browser) -> Result<Keys> {
    Err("chromium cookie decryption on Windows is not supported because current browsers use App-Bound Encryption".into())
  }

  #[cfg(any(target_os = "macos", target_os = "linux"))]
  fn derive(password: &[u8], rounds: u32) -> Vec<u8> {
    let mut key = [0u8; 16];
    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password, b"saltysalt", rounds, &mut key);
    key.to_vec()
  }

  /// Decrypt an `encrypted_value` blob using AES-128-CBC, picking the `v10` or `v11` key by the
  /// blob's version prefix.
  #[cfg(any(target_os = "macos", target_os = "linux"))]
  pub(super) fn value(keys: &Keys, domain: &str, enc: &[u8]) -> Result<String> {
    use cbc::cipher::{BlockModeDecrypt, KeyIvInit, block_padding::Pkcs7};
    type Aes128CbcDec = cbc::Decryptor<aes::Aes128>;

    if enc.len() < 3 {
      return Ok(String::new());
    }

    let (prefix, ct) = enc.split_at(3);
    let Some(key) = keys.for_prefix(prefix) else {
      // No key for this cookie's scheme (e.g. a `v11` cookie but no keyring entry found) — skip
      // it rather than failing every other cookie in the profile.
      return Ok(String::new());
    };

    let iv = [0x20u8; 16];
    let pt = Aes128CbcDec::new_from_slices(key, &iv)
      .map_err(|e| format!("cipher init failed: {e}"))?
      .decrypt_padded_vec::<Pkcs7>(ct)
      .map_err(|e| format!("decrypt failed: {e}"))?;

    Ok(String::from_utf8_lossy(strip_domain_hash(domain, &pt)).into_owned())
  }

  /// Newer Chromium prepends `SHA256(host_key)` (32 bytes) to the plaintext to
  /// bind a cookie to its domain. Strip it when present, leave older values as-is.
  #[cfg(any(target_os = "macos", target_os = "linux"))]
  fn strip_domain_hash<'a>(domain: &str, pt: &'a [u8]) -> &'a [u8] {
    use sha2::{Digest, Sha256};

    if pt.len() >= 32 && pt[..32] == Sha256::digest(domain.as_bytes())[..] { &pt[32..] } else { pt }
  }

  #[cfg(target_os = "windows")]
  pub(super) fn value(_keys: &Keys, _domain: &str, _enc: &[u8]) -> Result<String> {
    Err("chromium cookie decryption on Windows is not supported because current browsers use App-Bound Encryption".into())
  }

  #[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
  mod tests {
    use super::*;
    use cbc::cipher::{BlockModeEncrypt, KeyIvInit, block_padding::Pkcs7};

    /// Build a `v10`/`v11`-style `encrypted_value` blob the way Chromium does: a 3-byte version
    /// prefix followed by AES-128-CBC(key, iv=" "*16) of the plaintext.
    fn encrypt(prefix: &[u8; 3], key: &[u8], plain: &[u8]) -> Vec<u8> {
      type Aes128CbcEnc = cbc::Encryptor<aes::Aes128>;

      let iv = [0x20u8; 16];
      let ct = Aes128CbcEnc::new_from_slices(key, &iv).unwrap().encrypt_padded_vec::<Pkcs7>(plain);

      let mut enc = prefix.to_vec();
      enc.extend(ct);
      enc
    }

    #[test]
    fn picks_v10_key_for_v10_cookies() {
      let v10 = derive(b"peanuts", 1);
      let keys = Keys::new(v10.clone(), None);
      let enc = encrypt(b"v10", &v10, b"hello");

      assert_eq!(value(&keys, "example.com", &enc).unwrap(), "hello");
    }

    #[test]
    fn picks_v11_key_for_v11_cookies_even_when_v10_key_differs() {
      let v10 = derive(b"peanuts", 1);
      let v11 = derive(b"real-keyring-password", 1);
      let keys = Keys::new(v10, Some(v11.clone()));
      let enc = encrypt(b"v11", &v11, b"session-token");

      assert_eq!(value(&keys, "example.com", &enc).unwrap(), "session-token");
    }

    #[test]
    fn strips_domain_hash_prefix_when_present() {
      use sha2::Digest;

      let v11 = derive(b"real-keyring-password", 1);
      let keys = Keys::new(derive(b"peanuts", 1), Some(v11.clone()));

      let mut plain = sha2::Sha256::digest(b"example.com").to_vec();
      plain.extend(b"session-token");
      let enc = encrypt(b"v11", &v11, &plain);

      assert_eq!(value(&keys, "example.com", &enc).unwrap(), "session-token");
    }

    #[test]
    fn v11_cookie_without_a_keyring_key_decodes_as_empty_instead_of_erroring() {
      let keys = Keys::new(derive(b"peanuts", 1), None);
      let enc = encrypt(b"v11", &derive(b"unavailable", 1), b"session-token");

      assert_eq!(value(&keys, "example.com", &enc).unwrap(), "");
    }

    #[test]
    fn unknown_prefix_decodes_as_empty_instead_of_erroring() {
      let keys = Keys::new(derive(b"peanuts", 1), None);
      assert_eq!(value(&keys, "example.com", b"v99whatever").unwrap(), "");
    }

    #[test]
    fn short_blob_decodes_as_empty() {
      let keys = Keys::new(derive(b"peanuts", 1), None);
      assert_eq!(value(&keys, "example.com", b"v1").unwrap(), "");
    }
  }
}
