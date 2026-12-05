//! Ceteris Link in the GPUI build: this machine shows and drives the live tabs
//! of another Ceteris over one encrypted TCP connection.
//!
//! New to new only (user decision, 2026-11-28). The wire keeps the Electron
//! app's Link v2 handshake and crypto (`docs/ceteris-link-protocol.md` in the
//! Electron tree: uint32 BE length frames, X25519 + HKDF-SHA256 with the token
//! in the IKM, AES-256-GCM with receiver kept counters, raw deflate for large
//! messages), but carries its own message set, named by [`MESSAGE_SET`].
//! Electron carries renderer IPC verbatim; this build has no renderer IPC, so
//! the host streams terminal bytes per pane and runs tab commands through the
//! Runtime API. An Electron peer fails the handshake with a clear error.
//!
//! Layers, each in its own file and free of GPUI types:
//! - `frame`, `crypto`, `handshake`, `message`: the wire.
//! - `ring`, `liveness`: output kept for resume (ADR-050), heartbeat and
//!   reconnect timing.
//! - `panes`, `screen`: the local panes a host streams, fed by the PTY output
//!   tap, and a pane's screen as VT bytes for a client that attaches.
//! - `host`, `client`: the two ends, each on its own threads.
//! - `connections`, `remote_pane`: open connections by host id, and the
//!   client side terminal session of one remote pane.
//!
//! Do not put views, settings rows or `NebulaWorkspace` code here; they live
//! in `gpui_shell/ceteris/link*.rs`. Never log a token or a decrypted payload.

pub(crate) mod client;
pub(crate) mod connections;
pub(crate) mod crypto;
pub(crate) mod frame;
pub(crate) mod handshake;
pub(crate) mod host;
pub(crate) mod liveness;
pub(crate) mod local_echo;
pub(crate) mod message;
pub(crate) mod mirror;
pub(crate) mod notices;
pub(crate) mod output_stats;
pub(crate) mod panes;
pub(crate) mod remote_pane;
pub(crate) mod ring;
pub(crate) mod screen;
pub(crate) mod test_runner;
pub(crate) mod type_ahead;

/// The Electron Link protocol version whose handshake and crypto we keep.
pub(crate) const LINK_VERSION: u32 = 2;

/// The message set carried inside the encrypted frames. Bump the number for
/// any change an older peer would misread; it is also bound into the session
/// keys, so a peer with another set cannot read a single frame.
pub(crate) const MESSAGE_SET: &str = "ceteris-next/1";

/// Default host port. Electron's stable, beta and dev channels use 38787 to
/// 38789, so this build sits ten above them and both apps can host at once.
pub(crate) const DEFAULT_PORT: u16 = 38797;

/// Plaintext handshake frames are tiny; the cap keeps an unauthenticated peer
/// from making us allocate (length prefix DoS).
pub(crate) const MAX_HANDSHAKE_BYTES: usize = 4 * 1024;

/// Encrypted frames after the handshake. Screen snapshots and output bursts
/// stay far below this.
pub(crate) const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;

/// Bytes in the random handshake nonces.
pub(crate) const NONCE_BYTES: usize = 16;

/// Random bytes in a host token (encoded as 43 base64url characters).
pub(crate) const TOKEN_BYTES: usize = 32;

/// Clients one host serves at once.
pub(crate) const MAX_CLIENTS: usize = 8;
