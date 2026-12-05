//! Handshake and the encrypted message stream on top of [`super::frame`].
//!
//! ```text
//! client                                           host
//!   hello { linkVersion, messageSet, key, nonce } ->
//!                                                <- hello-ack { same fields }
//!   both derive keys (crypto.rs)
//!   [enc] auth { name, version, clientId, features } ->   opening it proves the token
//!                                                <- [enc] auth-ok | auth-rejected
//! ```
//!
//! A wrong token is never named on the wire: the host closes silently, and the
//! client reports the close right after its `auth` as [`LinkFailure::Token`].
//! An Electron peer is recognised from its missing `messageSet` and gets a
//! readable `handshake-error` (code `version-mismatch`, which Electron shows).
//!
//! Do not put session logic (tabs, panes, rings) here; `host.rs` and
//! `client.rs` own that.

use std::fmt;
use std::io::{self, Read, Write};

use base64::Engine as _;

use super::crypto::{self, EphemeralKey, FrameCipher, KeyInputs};
use super::frame::{read_frame, write_frame};
use super::message::{self, HandshakeMessage, Message};
use super::{LINK_VERSION, MAX_FRAME_BYTES, MAX_HANDSHAKE_BYTES, MESSAGE_SET, NONCE_BYTES};

/// Limit for the first encrypted frame, before the peer has proven the token.
const AUTH_FRAME_LIMIT: usize = 64 * 1024;

/// Why a connection could not be set up, in the terms the UI shows.
#[derive(Debug)]
pub(crate) enum LinkFailure {
    /// The network: refused, unreachable, timed out, reset.
    Io(io::Error),
    /// The host closed right after our `auth`: almost always a token mismatch.
    Token,
    /// The peer is the Electron Ceteris (no message set).
    ElectronPeer,
    /// The peer speaks another Link version or message set.
    Version { ours: String, theirs: String },
    /// The host answered `handshake-error` or `auth-rejected`.
    Refused { code: String, message: String },
    /// The peer sent something this build cannot read.
    Protocol(String),
}

impl fmt::Display for LinkFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "network: {error}"),
            Self::Token => write!(
                f,
                "the host closed the connection after the handshake; the token most likely \
                 differs from the host's"
            ),
            Self::ElectronPeer => write!(
                f,
                "the peer runs the Electron Ceteris; Link in this build connects only to the \
                 new Ceteris"
            ),
            Self::Version { ours, theirs } => {
                write!(f, "Link version differs: this build {ours}, the peer {theirs}")
            },
            Self::Refused { code, message } => write!(f, "refused ({code}): {message}"),
            Self::Protocol(message) => write!(f, "protocol: {message}"),
        }
    }
}

impl From<io::Error> for LinkFailure {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

fn ours() -> String {
    format!("v{LINK_VERSION} {MESSAGE_SET}")
}

/// The sending half of an established connection.
pub(crate) struct SecureWriter<W> {
    inner: W,
    cipher: FrameCipher,
    deflate: bool,
}

impl<W: Write> SecureWriter<W> {
    pub(crate) fn new(inner: W, cipher: FrameCipher, deflate: bool) -> Self {
        Self { inner, cipher, deflate }
    }

    /// Encrypts and writes one message; returns the bytes put on the wire.
    pub(crate) fn send(&mut self, message: &Message) -> io::Result<usize> {
        let plain = message::encode(message, self.deflate)?;
        let frame = self.cipher.encrypt(&plain)?;
        write_frame(&mut self.inner, &frame)?;
        self.inner.flush()?;
        Ok(frame.len() + 4)
    }

    pub(crate) fn get_ref(&self) -> &W {
        &self.inner
    }
}

/// The receiving half of an established connection.
pub(crate) struct SecureReader<R> {
    inner: R,
    cipher: FrameCipher,
}

impl<R: Read> SecureReader<R> {
    pub(crate) fn new(inner: R, cipher: FrameCipher) -> Self {
        Self { inner, cipher }
    }

    /// The next message, or `None` when the peer closed between frames. The
    /// byte count is the frame's size on the wire.
    pub(crate) fn recv(&mut self) -> io::Result<Option<(Message, usize)>> {
        let Some(frame) = read_frame(&mut self.inner, MAX_FRAME_BYTES)? else {
            return Ok(None);
        };
        let plain = self.cipher.decrypt(&frame)?;
        Ok(Some((message::decode(&plain)?, frame.len() + 4)))
    }
}

/// Keys and the peer's first encrypted message.
pub(crate) struct Established {
    pub send: FrameCipher,
    pub receive: FrameCipher,
    /// Client side: `AuthOk`. Host side: `Auth`.
    pub peer: Message,
}

fn send_plain(stream: &mut impl Write, message: &HandshakeMessage) -> io::Result<()> {
    let json = serde_json::to_vec(message).map_err(io::Error::other)?;
    write_frame(stream, &json)?;
    stream.flush()
}

fn recv_plain(stream: &mut impl Read) -> Result<HandshakeMessage, LinkFailure> {
    let frame = read_frame(stream, MAX_HANDSHAKE_BYTES)?.ok_or_else(|| {
        LinkFailure::Io(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "the peer closed the connection during the handshake",
        ))
    })?;
    serde_json::from_slice(&frame).map_err(|error| {
        LinkFailure::Protocol(format!("unreadable handshake message ({error}); not Ceteris Link?"))
    })
}

fn key_bytes(text: &str, what: &str) -> Result<[u8; 32], LinkFailure> {
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| LinkFailure::Protocol(format!("{what} is not 32 bytes of base64")))
}

fn nonce_bytes(text: &str, what: &str) -> Result<[u8; NONCE_BYTES], LinkFailure> {
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| LinkFailure::Protocol(format!("{what} is not {NONCE_BYTES} bytes of base64")))
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Runs the client side. `auth` must be a [`Message::Auth`]. Returns the
/// host's `AuthOk`; `AuthRejected` becomes [`LinkFailure::Refused`].
pub(crate) fn client<S: Read + Write>(
    stream: &mut S,
    token: &str,
    auth: &Message,
) -> Result<Established, LinkFailure> {
    debug_assert!(matches!(auth, Message::Auth { .. }));
    let key = EphemeralKey::generate()?;
    let nonce = crypto::generate_nonce()?;
    send_plain(
        stream,
        &HandshakeMessage::Hello {
            link_version: LINK_VERSION,
            message_set: Some(MESSAGE_SET.to_owned()),
            client_public_key: b64(&key.public()),
            client_nonce: b64(&nonce),
        },
    )?;
    let (server_public, server_nonce) = match recv_plain(stream)? {
        HandshakeMessage::HelloAck { link_version, message_set, server_public_key, server_nonce } => {
            match message_set {
                None => return Err(LinkFailure::ElectronPeer),
                Some(set) if set != MESSAGE_SET || link_version != LINK_VERSION => {
                    return Err(LinkFailure::Version {
                        ours: ours(),
                        theirs: format!("v{link_version} {set}"),
                    });
                },
                Some(_) => {},
            }
            (key_bytes(&server_public_key, "server key")?, nonce_bytes(&server_nonce, "server nonce")?)
        },
        HandshakeMessage::HandshakeError { code, message } => {
            return Err(LinkFailure::Refused { code, message });
        },
        HandshakeMessage::Hello { .. } => {
            return Err(LinkFailure::Protocol("the peer sent hello; it is a client, not a host".into()));
        },
    };
    let keys = crypto::derive_keys(KeyInputs {
        own: &key,
        peer_public: &server_public,
        client_public: &key.public(),
        server_public: &server_public,
        client_nonce: &nonce,
        server_nonce: &server_nonce,
        token,
    })?;
    let mut send = FrameCipher::new(&keys.client_to_server, "c2s");
    let mut receive = FrameCipher::new(&keys.server_to_client, "s2c");
    let plain = message::encode(auth, false)?;
    write_frame(stream, &send.encrypt(&plain)?)?;
    stream.flush()?;
    let frame = match read_frame(stream, MAX_FRAME_BYTES) {
        Ok(Some(frame)) => frame,
        Ok(None) => return Err(LinkFailure::Token),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted
            ) =>
        {
            return Err(LinkFailure::Token);
        },
        Err(error) => return Err(error.into()),
    };
    let plain = receive.decrypt(&frame).map_err(|_| LinkFailure::Token)?;
    match message::decode(&plain)? {
        peer @ Message::AuthOk { .. } => Ok(Established { send, receive, peer }),
        Message::AuthRejected { code, message } => Err(LinkFailure::Refused { code, message }),
        other => Err(LinkFailure::Protocol(format!("expected auth-ok, got {other:?}"))),
    }
}

/// Runs the host side up to and including reading the client's `auth`. The
/// caller answers it with `auth-ok` or `auth-rejected`. A wrong token returns
/// [`LinkFailure::Token`] without anything sent; the caller just closes.
pub(crate) fn host<S: Read + Write>(stream: &mut S, token: &str) -> Result<Established, LinkFailure> {
    let (client_public, client_nonce) = match recv_plain(stream)? {
        HandshakeMessage::Hello { link_version, message_set, client_public_key, client_nonce } => {
            let theirs = match &message_set {
                None => "the Electron Ceteris".to_owned(),
                Some(set) => format!("v{link_version} {set}"),
            };
            if message_set.as_deref() != Some(MESSAGE_SET) || link_version != LINK_VERSION {
                // `version-mismatch` is a code the Electron client shows as is.
                send_plain(
                    stream,
                    &HandshakeMessage::HandshakeError {
                        code: "version-mismatch".into(),
                        message: format!(
                            "This host runs the new Ceteris (Link {}). It accepts only the same \
                             app; the client is {theirs}.",
                            ours()
                        ),
                    },
                )?;
                return Err(match message_set {
                    None => LinkFailure::ElectronPeer,
                    Some(_) => LinkFailure::Version { ours: ours(), theirs },
                });
            }
            (key_bytes(&client_public_key, "client key")?, nonce_bytes(&client_nonce, "client nonce")?)
        },
        other => {
            return Err(LinkFailure::Protocol(format!("expected hello, got {other:?}")));
        },
    };
    let key = EphemeralKey::generate()?;
    let nonce = crypto::generate_nonce()?;
    send_plain(
        stream,
        &HandshakeMessage::HelloAck {
            link_version: LINK_VERSION,
            message_set: Some(MESSAGE_SET.to_owned()),
            server_public_key: b64(&key.public()),
            server_nonce: b64(&nonce),
        },
    )?;
    let keys = crypto::derive_keys(KeyInputs {
        own: &key,
        peer_public: &client_public,
        client_public: &client_public,
        server_public: &key.public(),
        client_nonce: &client_nonce,
        server_nonce: &nonce,
        token,
    })?;
    let send = FrameCipher::new(&keys.server_to_client, "s2c");
    let mut receive = FrameCipher::new(&keys.client_to_server, "c2s");
    let frame = read_frame(stream, AUTH_FRAME_LIMIT)?.ok_or_else(|| {
        LinkFailure::Io(io::Error::new(io::ErrorKind::UnexpectedEof, "the client left before auth"))
    })?;
    let plain = receive.decrypt(&frame).map_err(|_| LinkFailure::Token)?;
    match message::decode(&plain)? {
        peer @ Message::Auth { .. } => Ok(Established { send, receive, peer }),
        other => Err(LinkFailure::Protocol(format!("expected auth, got {other:?}"))),
    }
}

#[cfg(test)]
mod tests;
