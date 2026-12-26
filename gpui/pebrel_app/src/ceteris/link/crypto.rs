//! Link v2 crypto, byte compatible with the Electron app's `link-crypto.ts`
//! except for the HKDF info string, which also names the message set.
//!
//! ```text
//! shared = X25519(own secret, peer public)          32 bytes, all zero is refused
//! ikm    = shared || utf8(token)                    the token never goes on the wire
//! salt   = client nonce || server nonce             16 + 16 bytes
//! info   = utf8("ceteris-link/v2 ceteris-next/1") || client public || server public
//! okm    = HKDF-SHA256(ikm, salt, info, 64)
//! keys   = okm[0..32] client to server, okm[32..64] server to client
//! nonce  = 4 zero bytes || u64 BE frame counter      kept by each side, never sent
//! ```
//!
//! The receiver keeps its own counter, so a replayed, reordered or dropped
//! frame fails authentication and the caller must close the connection.
//! Do not reuse a [`FrameCipher`] across connections: every connection derives
//! fresh keys, which is what makes counter nonces safe.

use std::io;

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use base64::Engine as _;
use curve25519_dalek::montgomery::MontgomeryPoint;
use zeroize::Zeroizing;

use super::{LINK_VERSION, MESSAGE_SET, NONCE_BYTES, TOKEN_BYTES};

const KEY_BYTES: usize = 32;
const TAG_BYTES: usize = 16;
/// GCM with counter nonces is safe far beyond this; the cap only catches a
/// counter that was reset by mistake long before it could wrap.
const MAX_FRAMES_PER_KEY: u64 = 1 << 48;

/// A one connection X25519 key pair (forward secrecy: a leaked token does not
/// open recorded traffic).
pub(crate) struct EphemeralKey {
    secret: Zeroizing<[u8; 32]>,
    public: [u8; 32],
}

impl EphemeralKey {
    /// A fresh key from the OS random source.
    pub(crate) fn generate() -> io::Result<Self> {
        let mut secret = Zeroizing::new([0u8; 32]);
        getrandom::fill(&mut secret[..]).map_err(|error| {
            io::Error::other(format!("link key generation: OS random source failed: {error}"))
        })?;
        Ok(Self::from_secret(*secret))
    }

    /// The key for a known secret; tests use RFC 7748 vectors.
    pub(crate) fn from_secret(secret: [u8; 32]) -> Self {
        let public = MontgomeryPoint::mul_base_clamped(secret).to_bytes();
        Self { secret: Zeroizing::new(secret), public }
    }

    pub(crate) fn public(&self) -> [u8; 32] {
        self.public
    }

    fn agree(&self, peer: &[u8; 32]) -> io::Result<Zeroizing<[u8; 32]>> {
        let shared = Zeroizing::new(MontgomeryPoint(*peer).mul_clamped(*self.secret).to_bytes());
        if shared.iter().all(|byte| *byte == 0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "link handshake: the X25519 shared secret is all zero, so the peer sent a \
                 low order public key. Possible causes: an active attacker, or a broken peer. \
                 Check who connects to this port.",
            ));
        }
        Ok(shared)
    }
}

/// The two directional keys of one connection.
pub(crate) struct SessionKeys {
    pub client_to_server: Zeroizing<[u8; KEY_BYTES]>,
    pub server_to_client: Zeroizing<[u8; KEY_BYTES]>,
}

/// Inputs of [`derive_keys`], named to keep client and server order straight.
pub(crate) struct KeyInputs<'a> {
    pub own: &'a EphemeralKey,
    pub peer_public: &'a [u8; 32],
    pub client_public: &'a [u8; 32],
    pub server_public: &'a [u8; 32],
    pub client_nonce: &'a [u8; NONCE_BYTES],
    pub server_nonce: &'a [u8; NONCE_BYTES],
    pub token: &'a str,
}

/// The HKDF info prefix. It names the Link version and the message set, so a
/// peer that differs in either derives other keys and cannot read a frame.
pub(crate) fn info_label() -> String {
    format!("ceteris-link/v{LINK_VERSION} {MESSAGE_SET}")
}

/// Derives both directional keys. Fails on an empty token or a zero secret.
pub(crate) fn derive_keys(inputs: KeyInputs<'_>) -> io::Result<SessionKeys> {
    if inputs.token.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "link handshake: the token is empty. Generate one in the host's Settings, \
             Ceteris Link, and copy it to the client.",
        ));
    }
    let shared = inputs.own.agree(inputs.peer_public)?;
    let mut ikm = Zeroizing::new(Vec::with_capacity(32 + inputs.token.len()));
    ikm.extend_from_slice(&shared[..]);
    ikm.extend_from_slice(inputs.token.as_bytes());
    let mut salt = [0u8; NONCE_BYTES * 2];
    salt[..NONCE_BYTES].copy_from_slice(inputs.client_nonce);
    salt[NONCE_BYTES..].copy_from_slice(inputs.server_nonce);
    let mut info = info_label().into_bytes();
    info.extend_from_slice(inputs.client_public);
    info.extend_from_slice(inputs.server_public);
    let okm = hkdf_sha256(&ikm, &salt, &info, KEY_BYTES * 2);
    let mut client_to_server = Zeroizing::new([0u8; KEY_BYTES]);
    let mut server_to_client = Zeroizing::new([0u8; KEY_BYTES]);
    client_to_server.copy_from_slice(&okm[..KEY_BYTES]);
    server_to_client.copy_from_slice(&okm[KEY_BYTES..]);
    Ok(SessionKeys { client_to_server, server_to_client })
}

/// RFC 5869 HKDF with SHA-256, for `len` up to 255 * 32 bytes.
fn hkdf_sha256(ikm: &[u8], salt: &[u8], info: &[u8], len: usize) -> Zeroizing<Vec<u8>> {
    use hmac::{Hmac, KeyInit as _, Mac as _};
    type HmacSha256 = Hmac<sha2::Sha256>;
    assert!(len <= 255 * 32, "HKDF-SHA256 output is limited to 8160 bytes");
    let mut extract = HmacSha256::new_from_slice(salt).expect("HMAC accepts any key length");
    extract.update(ikm);
    let prk = Zeroizing::new(extract.finalize().into_bytes().to_vec());
    let mut okm = Zeroizing::new(Vec::with_capacity(len));
    let mut previous: Vec<u8> = Vec::new();
    let mut counter = 1u8;
    while okm.len() < len {
        let mut expand = HmacSha256::new_from_slice(&prk).expect("HMAC accepts any key length");
        expand.update(&previous);
        expand.update(info);
        expand.update(&[counter]);
        previous = expand.finalize().into_bytes().to_vec();
        let take = (len - okm.len()).min(previous.len());
        okm.extend_from_slice(&previous[..take]);
        counter = counter.wrapping_add(1);
    }
    okm
}

/// One direction of an authenticated stream.
pub(crate) struct FrameCipher {
    cipher: Aes256Gcm,
    counter: u64,
    direction: &'static str,
}

impl FrameCipher {
    pub(crate) fn new(key: &[u8; KEY_BYTES], direction: &'static str) -> Self {
        Self { cipher: Aes256Gcm::new(key.into()), counter: 0, direction }
    }

    fn nonce(&self) -> io::Result<[u8; 12]> {
        if self.counter >= MAX_FRAMES_PER_KEY {
            return Err(io::Error::other(format!(
                "link cipher {}: {} frames under one key; a counter was reused across \
                 connections, which is a bug. Reconnect to get fresh keys.",
                self.direction, self.counter
            )));
        }
        let mut nonce = [0u8; 12];
        nonce[4..].copy_from_slice(&self.counter.to_be_bytes());
        Ok(nonce)
    }

    /// Ciphertext followed by the 16 byte tag.
    pub(crate) fn encrypt(&mut self, plaintext: &[u8]) -> io::Result<Vec<u8>> {
        let nonce = self.nonce()?;
        let nonce = Nonce::try_from(&nonce[..]).expect("a GCM nonce is 12 bytes");
        let frame = self.cipher.encrypt(&nonce, plaintext).map_err(|_| {
            io::Error::other(format!("link cipher {}: AES-GCM encryption failed", self.direction))
        })?;
        self.counter += 1;
        Ok(frame)
    }

    /// Opens the next frame. Any failure means a wrong token, tampering, or a
    /// replayed or reordered frame; the caller must close the connection.
    pub(crate) fn decrypt(&mut self, frame: &[u8]) -> io::Result<Vec<u8>> {
        if frame.len() < TAG_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "link cipher {}: frame of {} bytes is shorter than the auth tag",
                    self.direction,
                    frame.len()
                ),
            ));
        }
        let nonce = self.nonce()?;
        let nonce = Nonce::try_from(&nonce[..]).expect("a GCM nonce is 12 bytes");
        let plaintext = self.cipher.decrypt(&nonce, frame).map_err(|_| {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!(
                    "link cipher {}: frame {} failed authentication. Possible causes: the two \
                     tokens differ (most common), the traffic was altered, or a frame was \
                     replayed. Compare the token on both machines.",
                    self.direction, self.counter
                ),
            )
        })?;
        self.counter += 1;
        Ok(plaintext)
    }
}

/// A new host token: 32 random bytes as unpadded base64url (43 characters),
/// the same shape the Electron app generates.
pub(crate) fn generate_token() -> io::Result<String> {
    let mut bytes = Zeroizing::new([0u8; TOKEN_BYTES]);
    getrandom::fill(&mut bytes[..]).map_err(|error| {
        io::Error::other(format!("link token: OS random source failed: {error}"))
    })?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&bytes[..]))
}

/// A fresh handshake nonce.
pub(crate) fn generate_nonce() -> io::Result<[u8; NONCE_BYTES]> {
    let mut nonce = [0u8; NONCE_BYTES];
    getrandom::fill(&mut nonce)
        .map_err(|error| io::Error::other(format!("link nonce: OS random source failed: {error}")))?;
    Ok(nonce)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
    }

    fn array32(text: &str) -> [u8; 32] {
        hex(text).try_into().unwrap()
    }

    #[test]
    fn x25519_matches_rfc_7748() {
        let alice = EphemeralKey::from_secret(array32(
            "77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a",
        ));
        let bob = EphemeralKey::from_secret(array32(
            "5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb",
        ));
        assert_eq!(
            alice.public(),
            array32("8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a")
        );
        assert_eq!(
            bob.public(),
            array32("de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f")
        );
        let shared = array32("4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742");
        assert_eq!(*alice.agree(&bob.public()).unwrap(), shared);
        assert_eq!(*bob.agree(&alice.public()).unwrap(), shared);
    }

    #[test]
    fn a_low_order_peer_key_is_refused() {
        let key = EphemeralKey::generate().unwrap();
        let error = key.agree(&[0u8; 32]).err().unwrap();
        assert!(error.to_string().contains("all zero"));
    }

    #[test]
    fn hkdf_matches_rfc_5869_case_1() {
        let okm = hkdf_sha256(&[0x0b; 22], &hex("000102030405060708090a0b0c"), &hex("f0f1f2f3f4f5f6f7f8f9"), 42);
        assert_eq!(
            okm.as_slice(),
            hex("3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865")
        );
    }

    fn keys(own: &EphemeralKey, peer: &EphemeralKey, client: bool, token: &str) -> SessionKeys {
        let (client_public, server_public) =
            if client { (own.public(), peer.public()) } else { (peer.public(), own.public()) };
        derive_keys(KeyInputs {
            own,
            peer_public: &peer.public(),
            client_public: &client_public,
            server_public: &server_public,
            client_nonce: &[1u8; NONCE_BYTES],
            server_nonce: &[2u8; NONCE_BYTES],
            token,
        })
        .unwrap()
    }

    #[test]
    fn both_sides_derive_the_same_directional_keys() {
        let client = EphemeralKey::generate().unwrap();
        let server = EphemeralKey::generate().unwrap();
        let a = keys(&client, &server, true, "token");
        let b = keys(&server, &client, false, "token");
        assert_eq!(*a.client_to_server, *b.client_to_server);
        assert_eq!(*a.server_to_client, *b.server_to_client);
        assert_ne!(*a.client_to_server, *a.server_to_client);
    }

    #[test]
    fn a_different_token_derives_keys_that_fail_authentication() {
        let client = EphemeralKey::generate().unwrap();
        let server = EphemeralKey::generate().unwrap();
        let a = keys(&client, &server, true, "right");
        let b = keys(&server, &client, false, "wrong");
        let mut send = FrameCipher::new(&a.client_to_server, "c2s");
        let mut receive = FrameCipher::new(&b.client_to_server, "c2s");
        let frame = send.encrypt(b"hello").unwrap();
        let error = receive.decrypt(&frame).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert!(error.to_string().contains("tokens differ"));
    }

    #[test]
    fn an_empty_token_is_refused() {
        let client = EphemeralKey::generate().unwrap();
        let server = EphemeralKey::generate().unwrap();
        let result = derive_keys(KeyInputs {
            own: &client,
            peer_public: &server.public(),
            client_public: &client.public(),
            server_public: &server.public(),
            client_nonce: &[0; NONCE_BYTES],
            server_nonce: &[0; NONCE_BYTES],
            token: "",
        });
        assert!(result.is_err());
    }

    #[test]
    fn frames_open_in_order_and_a_replay_or_skip_fails() {
        let key = [9u8; 32];
        let mut send = FrameCipher::new(&key, "s2c");
        let mut receive = FrameCipher::new(&key, "s2c");
        let first = send.encrypt(b"one").unwrap();
        let second = send.encrypt(b"two").unwrap();
        let third = send.encrypt(b"three").unwrap();
        assert_eq!(receive.decrypt(&first).unwrap(), b"one");
        assert!(receive.decrypt(&first).is_err(), "a replayed frame must fail");
        let mut fresh = FrameCipher::new(&key, "s2c");
        fresh.decrypt(&first).unwrap();
        assert!(fresh.decrypt(&third).is_err(), "a skipped frame must fail");
        let mut again = FrameCipher::new(&key, "s2c");
        again.decrypt(&first).unwrap();
        assert_eq!(again.decrypt(&second).unwrap(), b"two");
    }

    #[test]
    fn a_short_frame_is_refused() {
        let mut receive = FrameCipher::new(&[1u8; 32], "c2s");
        assert_eq!(receive.decrypt(&[0u8; 15]).unwrap_err().kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn tokens_are_43_base64url_characters_and_differ() {
        let a = generate_token().unwrap();
        let b = generate_token().unwrap();
        assert_eq!(a.len(), 43);
        assert!(a.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
        assert_ne!(a, b);
    }
}
