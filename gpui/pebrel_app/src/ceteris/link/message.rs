//! The `ceteris-next/1` message set and its plaintext codec.
//!
//! Handshake messages are plaintext JSON with the Electron field names, so an
//! Electron peer gets a readable error instead of silence. Everything after
//! the handshake is a [`Message`]: JSON whose first byte is `{`, or `0x01`
//! followed by raw deflate of that JSON (ADR-056). A side compresses only when
//! both declared [`FEATURE_DEFLATE`] and the JSON is at least
//! [`DEFLATE_MIN_BYTES`]; the receiver accepts both forms.
//!
//! Terminal bytes travel as [`Bytes`], a latin1 string (one char per byte):
//! JSON escapes keep it valid, and unlike base64 it compresses as well as the
//! raw stream does.
//!
//! Adding a message type or an optional field keeps the set; an older peer
//! ignores unknown types ([`Message::Unknown`]). Renaming or removing one, or
//! changing a field's type, needs a new [`super::MESSAGE_SET`].

use std::io::{self, Read as _, Write as _};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::MAX_FRAME_BYTES;

/// Both ends compress large messages.
pub(crate) const FEATURE_DEFLATE: &str = "deflate";
/// The host answers bandwidth probes (connection test, ADR-055).
pub(crate) const FEATURE_PROBE: &str = "probe";
/// The host takes pasted images for its panes (ADR-062).
pub(crate) const FEATURE_PASTE_IMAGE: &str = "paste-image";
/// Features this build declares in `auth` and `auth-ok`.
pub(crate) const FEATURES: &[&str] = &[FEATURE_DEFLATE, FEATURE_PROBE, FEATURE_PASTE_IMAGE];

/// Smaller messages are sent as JSON even when deflate is on.
pub(crate) const DEFLATE_MIN_BYTES: usize = 512;
const DEFLATE_MARKER: u8 = 0x01;

/// Raw bytes carried as a latin1 JSON string.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Bytes(pub Vec<u8>);

impl Serialize for Bytes {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let text: String = self.0.iter().map(|byte| char::from(*byte)).collect();
        serializer.serialize_str(&text)
    }
}

impl<'de> Deserialize<'de> for Bytes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.chars()
            .map(|ch| u8::try_from(u32::from(ch)).ok())
            .collect::<Option<Vec<u8>>>()
            .map(Bytes)
            .ok_or_else(|| serde::de::Error::custom("link bytes hold a character above U+00FF"))
    }
}

/// Plaintext handshake messages, field for field the Electron shapes plus the
/// optional `messageSet`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub(crate) enum HandshakeMessage {
    Hello {
        link_version: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message_set: Option<String>,
        /// base64 of the raw 32 byte X25519 key.
        client_public_key: String,
        client_nonce: String,
    },
    HelloAck {
        link_version: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message_set: Option<String>,
        server_public_key: String,
        server_nonce: String,
    },
    /// Only for failures unrelated to the token; a wrong token gets silence.
    HandshakeError { code: String, message: String },
}

/// Where a client stands in one pane's output; `after` is a byte offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PaneCursor {
    pub pane: u64,
    pub after: u64,
}

/// One pane of a host tab, as a client lists and draws it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LinkPane {
    pub id: u64,
    pub title: String,
    pub cwd: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    /// Agent kind (`claude`, `codex`, ...) when the host recognises one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub state: crate::runtime_api::RuntimeTaskState,
    /// Bumps on every state change, so a client can tell two equal states apart.
    #[serde(default)]
    pub state_seq: u64,
    /// The host can stream this pane; panes of SSH or serial tabs cannot.
    pub streamable: bool,
}

/// One host tab: a pane or a split tree of panes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LinkTab {
    /// `w<window>:<tab id>`; stable while the tab lives.
    pub id: String,
    pub title: String,
    pub active: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<crate::runtime_api::RuntimeLayout>,
    pub panes: Vec<LinkPane>,
    /// The host window holding the tab; commands such as `tab.close` name it.
    pub window: u64,
}

/// Encrypted messages of `ceteris-next/1`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub(crate) enum Message {
    /// Client to host, first encrypted frame. `client_id` is stable per client
    /// install so the host can keep its rings warm across reconnects.
    Auth {
        name: String,
        version: String,
        client_id: String,
        #[serde(default)]
        features: Vec<String>,
    },
    AuthOk {
        host_name: String,
        version: String,
        #[serde(default)]
        features: Vec<String>,
    },
    AuthRejected { code: String, message: String },
    Ping { t: u64 },
    Pong { t: u64 },
    /// Graceful close; the receiver does not reconnect on its own.
    Bye {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// Host to client: every tab the host shares, sent on connect and change.
    Tabs { revision: u64, tabs: Vec<LinkTab> },
    /// Client to host: stream this pane. `after` is the byte offset the client
    /// already holds (a resume); `None` asks for the current screen.
    Attach {
        pane: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<u64>,
    },
    Detach { pane: u64 },
    /// Host to client, answers `attach`. With `screen`, the client resets the
    /// pane's terminal and feeds those bytes (the host screen redrawn, and
    /// `seq` is where they end). Without it, output after the client's `after`
    /// follows in `output` messages.
    Attached {
        pane: u64,
        seq: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        screen: Option<Bytes>,
        cols: u16,
        rows: u16,
    },
    /// Host to client: pane output ending at byte offset `seq`.
    Output { pane: u64, seq: u64, data: Bytes },
    /// Host to client: the pane's PTY size changed (a host window or another
    /// client resized it). The client resizes its copy of the grid to match.
    PaneSize { pane: u64, cols: u16, rows: u16 },
    /// Host to client: the pane closed or can no longer be streamed.
    PaneGone { pane: u64 },
    /// Client to host: bytes for the pane's PTY, exactly as a local key press
    /// would write them.
    Input { pane: u64, data: Bytes },
    /// Client to host: the pane's size on the client.
    Resize { pane: u64, cols: u16, rows: u16 },
    /// Client to host: a Runtime API call from the allowlist in `host.rs`.
    Command {
        id: u64,
        method: String,
        #[serde(default)]
        params: serde_json::Value,
    },
    CommandResult {
        id: u64,
        ok: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<serde_json::Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    /// Client to host: an image pasted into `pane`. The host saves it where
    /// the pane's program can read it (a temp file, the WSL view of one, or
    /// an SFTP upload for an SSH pane) and answers with a `command-result`
    /// whose result is the path to type. Base64, because image bytes as
    /// latin1 JSON can grow sixfold and a 5 MB image must fit one frame.
    PasteImage {
        id: u64,
        pane: u64,
        image: String,
        /// `png` or `jpg`.
        extension: String,
    },
    /// Client to host: send `bytes` random bytes back (download test).
    Probe { id: u64, bytes: u32 },
    /// Test data, never compressed (random bytes would not shrink).
    ProbeData { id: u64, data: String },
    /// The sender finished a probe; `chars` is what it sent.
    ProbeEnd { id: u64, chars: u64 },
    /// Host to client: what it received of an upload probe.
    ProbeAck { id: u64, chars: u64 },
    /// A type from a newer peer; ignored.
    #[serde(other)]
    Unknown,
}

impl Message {
    /// Probe data is random and would only grow under deflate.
    fn compressible(&self) -> bool {
        !matches!(self, Self::ProbeData { .. } | Self::PasteImage { .. })
    }
}

/// The plaintext of one frame. `deflate` is true only when both ends declared
/// [`FEATURE_DEFLATE`].
pub(crate) fn encode(message: &Message, deflate: bool) -> io::Result<Vec<u8>> {
    let json = serde_json::to_vec(message).map_err(|error| {
        io::Error::new(io::ErrorKind::InvalidInput, format!("link encode: {error}"))
    })?;
    if !deflate || json.len() < DEFLATE_MIN_BYTES || !message.compressible() {
        return Ok(json);
    }
    let mut encoder = flate2::write::DeflateEncoder::new(
        Vec::with_capacity(json.len() / 2 + 1),
        flate2::Compression::fast(),
    );
    encoder.write_all(&json)?;
    let packed = encoder.finish()?;
    if packed.len() + 1 >= json.len() {
        return Ok(json);
    }
    let mut out = Vec::with_capacity(packed.len() + 1);
    out.push(DEFLATE_MARKER);
    out.extend_from_slice(&packed);
    Ok(out)
}

/// Reads one frame's plaintext in either form. Inflation stops at
/// [`MAX_FRAME_BYTES`], so a deflate bomb cannot exhaust memory.
pub(crate) fn decode(plaintext: &[u8]) -> io::Result<Message> {
    let json = match plaintext.first() {
        Some(b'{') => std::borrow::Cow::Borrowed(plaintext),
        Some(&DEFLATE_MARKER) => {
            let mut json = Vec::new();
            let mut decoder = flate2::read::DeflateDecoder::new(&plaintext[1..])
                .take(MAX_FRAME_BYTES as u64 + 1);
            decoder.read_to_end(&mut json).map_err(|error| {
                io::Error::new(io::ErrorKind::InvalidData, format!("link inflate: {error}"))
            })?;
            if json.len() > MAX_FRAME_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("link inflate: message exceeds {MAX_FRAME_BYTES} bytes"),
                ));
            }
            std::borrow::Cow::Owned(json)
        },
        other => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("link decode: unknown plaintext form {other:?}; expected JSON or deflate"),
            ));
        },
    };
    serde_json::from_slice(&json).map_err(|error| {
        io::Error::new(io::ErrorKind::InvalidData, format!("link decode: {error}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(len: usize) -> Message {
        let data: Vec<u8> = (0..len).map(|i| (i % 256) as u8).collect();
        Message::Output { pane: 7, seq: len as u64, data: Bytes(data) }
    }

    #[test]
    fn every_byte_value_round_trips() {
        let message = output(256);
        let plain = encode(&message, false).unwrap();
        assert_eq!(plain[0], b'{');
        assert_eq!(decode(&plain).unwrap(), message);
    }

    #[test]
    fn large_messages_deflate_only_when_negotiated() {
        let message = Message::Output { pane: 1, seq: 9, data: Bytes(vec![b'a'; 4096]) };
        let packed = encode(&message, true).unwrap();
        assert_eq!(packed[0], DEFLATE_MARKER);
        assert!(packed.len() < 200, "{}", packed.len());
        assert_eq!(decode(&packed).unwrap(), message);
        assert_eq!(encode(&message, false).unwrap()[0], b'{');
    }

    #[test]
    fn small_messages_stay_json() {
        let message = Message::Ping { t: 5 };
        assert_eq!(encode(&message, true).unwrap()[0], b'{');
    }

    #[test]
    fn probe_data_is_never_compressed() {
        let message = Message::ProbeData { id: 1, data: "A".repeat(4096) };
        assert_eq!(encode(&message, true).unwrap()[0], b'{');
    }

    #[test]
    fn an_unknown_type_decodes_as_unknown() {
        let message = decode(br#"{"type":"from-the-future","x":1}"#).unwrap();
        assert_eq!(message, Message::Unknown);
    }

    #[test]
    fn a_deflate_bomb_is_refused() {
        let mut encoder =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        encoder.write_all(b"{\"type\":\"ping\",\"t\":1,\"pad\":\"").unwrap();
        let zeros = vec![b'0'; 1024 * 1024];
        for _ in 0..9 {
            encoder.write_all(&zeros).unwrap();
        }
        let mut bomb = vec![DEFLATE_MARKER];
        bomb.extend(encoder.finish().unwrap());
        let error = decode(&bomb).unwrap_err();
        assert!(error.to_string().contains("exceeds"), "{error}");
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(decode(b"").is_err());
        assert!(decode(b"\x02abc").is_err());
        assert!(decode(b"{not json").is_err());
        assert!(decode(b"{\"type\":\"output\",\"pane\":1,\"seq\":1,\"data\":\"\\u0100\"}").is_err());
    }

    #[test]
    fn handshake_uses_the_electron_field_names() {
        let hello = HandshakeMessage::Hello {
            link_version: 2,
            message_set: Some("ceteris-next/1".into()),
            client_public_key: "a".into(),
            client_nonce: "b".into(),
        };
        let json = serde_json::to_string(&hello).unwrap();
        assert_eq!(
            json,
            r#"{"type":"hello","linkVersion":2,"messageSet":"ceteris-next/1","clientPublicKey":"a","clientNonce":"b"}"#
        );
        let electron: HandshakeMessage = serde_json::from_str(
            r#"{"type":"hello-ack","linkVersion":2,"serverPublicKey":"k","serverNonce":"n"}"#,
        )
        .unwrap();
        assert!(matches!(electron, HandshakeMessage::HelloAck { message_set: None, .. }));
    }
}
