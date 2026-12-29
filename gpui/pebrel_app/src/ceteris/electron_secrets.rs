//! Read secrets the Electron build stored with `safeStorage` (Chromium
//! `os_crypt` on Windows): `Local State` holds `os_crypt.encrypted_key`, a
//! base64 `DPAPI` + DPAPI blob that unwraps to an AES-256 key; each secret is
//! `v10` + 12 byte nonce + AES-GCM ciphertext and tag, base64 in the store.
//!
//! Only used by the user-started Electron import. Decrypted values go straight
//! to the credential store; never log them or write them to a file.

use std::fmt;

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use base64::Engine as _;
use serde_json::Value;

#[derive(Debug)]
pub(crate) enum SecretError {
    /// `Local State` is missing or has no `os_crypt.encrypted_key`.
    NoKey(String),
    /// Windows refused to unwrap the key: another user or another PC.
    Unwrap(std::io::Error),
    /// The stored value is not a `v10` AES-GCM blob or fails authentication.
    Decrypt(String),
}

impl fmt::Display for SecretError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoKey(detail) => write!(
                f,
                "import Electron secrets: no encryption key ({detail}). Pick the data folder \
                 itself, which holds the Local State file."
            ),
            Self::Unwrap(error) => write!(
                f,
                "import Electron secrets: Windows would not unlock the key ({error}). The \
                 folder was copied from another user or PC; enter the secrets again."
            ),
            Self::Decrypt(detail) => write!(
                f,
                "import Electron secrets: a saved value cannot be decrypted ({detail}). Enter \
                 it again in Settings."
            ),
        }
    }
}

impl std::error::Error for SecretError {}

/// The AES key from the bytes of Chromium's `Local State` file.
///
/// # Errors
/// See [`SecretError`].
pub(crate) fn master_key(
    local_state: &[u8],
    unwrap: impl Fn(&[u8]) -> std::io::Result<Vec<u8>>,
) -> Result<Vec<u8>, SecretError> {
    let state: Value = serde_json::from_slice(local_state)
        .map_err(|error| SecretError::NoKey(format!("Local State is not JSON: {error}")))?;
    let encoded = state["os_crypt"]["encrypted_key"]
        .as_str()
        .ok_or_else(|| SecretError::NoKey("os_crypt.encrypted_key missing".to_owned()))?;
    let wrapped = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|error| SecretError::NoKey(format!("encrypted_key is not base64: {error}")))?;
    let wrapped = wrapped
        .strip_prefix(b"DPAPI")
        .ok_or_else(|| SecretError::NoKey("encrypted_key lacks the DPAPI prefix".to_owned()))?;
    let key = unwrap(wrapped).map_err(SecretError::Unwrap)?;
    if key.len() != 32 {
        return Err(SecretError::NoKey(format!("key is {} bytes, expected 32", key.len())));
    }
    Ok(key)
}

/// Decrypt one base64 `safeStorage` value with `key`.
///
/// # Errors
/// See [`SecretError::Decrypt`].
pub(crate) fn decrypt(key: &[u8], encoded: &str) -> Result<String, SecretError> {
    let blob = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .map_err(|error| SecretError::Decrypt(format!("not base64: {error}")))?;
    let body = blob
        .strip_prefix(b"v10")
        .ok_or_else(|| SecretError::Decrypt("missing the v10 prefix".to_owned()))?;
    if body.len() < 12 + 16 {
        return Err(SecretError::Decrypt("value is too short".to_owned()));
    }
    let (nonce, ciphertext) = body.split_at(12);
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|error| SecretError::Decrypt(format!("bad key: {error}")))?;
    let plain = cipher
        .decrypt(Nonce::from_slice(nonce), ciphertext)
        .map_err(|_| SecretError::Decrypt("authentication failed".to_owned()))?;
    String::from_utf8(plain).map_err(|error| SecretError::Decrypt(error.to_string()))
}

/// The OpenRouter key from an Electron data folder, if one was saved.
///
/// # Errors
/// See [`SecretError`]; a folder without `secrets.json` or without a key is
/// `Ok(None)`.
pub(crate) fn openrouter_key(source: &std::path::Path) -> Result<Option<String>, SecretError> {
    let Ok(bytes) = std::fs::read(source.join("secrets.json")) else { return Ok(None) };
    let secrets: Value = serde_json::from_slice(&bytes)
        .map_err(|error| SecretError::Decrypt(format!("secrets.json: {error}")))?;
    let Some(encoded) = secrets["nextPromptKey"].as_str().filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let local_state = std::fs::read(source.join("Local State"))
        .map_err(|error| SecretError::NoKey(format!("Local State: {error}")))?;
    let key = master_key(&local_state, crate::platform::dpapi::unprotect)?;
    decrypt(&key, encoded).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build what Electron writes: a key wrapped with `wrap`, and a value.
    fn fixture(wrap: impl Fn(&[u8]) -> Vec<u8>, plain: &str) -> (Vec<u8>, String) {
        let key = [7u8; 32];
        let mut wrapped = b"DPAPI".to_vec();
        wrapped.extend(wrap(&key));
        let state = serde_json::json!({
            "os_crypt": {"encrypted_key": base64::engine::general_purpose::STANDARD.encode(wrapped)}
        });
        let nonce = [3u8; 12];
        let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
        let mut blob = b"v10".to_vec();
        blob.extend(nonce);
        blob.extend(cipher.encrypt(Nonce::from_slice(&nonce), plain.as_bytes()).unwrap());
        (state.to_string().into_bytes(), base64::engine::general_purpose::STANDARD.encode(blob))
    }

    #[test]
    fn safe_storage_values_decrypt_with_the_unwrapped_key() {
        let (state, value) = fixture(|key| key.to_vec(), "sk-or-123");
        let key = master_key(&state, |wrapped| Ok(wrapped.to_vec())).unwrap();
        assert_eq!(decrypt(&key, &value).unwrap(), "sk-or-123");
        let mut tampered = base64::engine::general_purpose::STANDARD.decode(&value).unwrap();
        *tampered.last_mut().unwrap() ^= 1;
        let tampered = base64::engine::general_purpose::STANDARD.encode(tampered);
        assert!(matches!(decrypt(&key, &tampered), Err(SecretError::Decrypt(_))));
        assert!(matches!(decrypt(&key, "djEx"), Err(SecretError::Decrypt(_))));
    }

    #[test]
    fn missing_or_foreign_keys_are_reported() {
        assert!(matches!(master_key(b"{}", |w| Ok(w.to_vec())), Err(SecretError::NoKey(_))));
        let (state, _) = fixture(|key| key.to_vec(), "x");
        let refused = master_key(&state, |_| Err(std::io::Error::other("other user")));
        assert!(matches!(refused, Err(SecretError::Unwrap(_))));
    }

    #[cfg(windows)]
    #[test]
    fn a_dpapi_wrapped_key_from_this_user_unwraps() {
        let (state, value) =
            fixture(|key| crate::platform::dpapi::protect(key).unwrap(), "sk-or-dpapi");
        let key = master_key(&state, crate::platform::dpapi::unprotect).unwrap();
        assert_eq!(decrypt(&key, &value).unwrap(), "sk-or-dpapi");
    }
}
