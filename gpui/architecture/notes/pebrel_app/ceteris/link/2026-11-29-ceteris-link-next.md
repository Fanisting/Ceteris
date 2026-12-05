# Ceteris Link in the GPUI build

## Status

Accepted on 2026-11-29 (user decision 2026-11-28: new to new only).

## Context

The Electron Ceteris lets one machine show and drive the live tabs of another
over Ceteris Link (Link v2: uint32 BE frames, X25519 + HKDF-SHA256 with the
token in the IKM, AES-256-GCM with receiver kept counters, raw deflate). Its
messages are the Electron renderer IPC carried verbatim, which this build does
not have. The user decided the GPUI build connects only to itself, keeping the
v2 handshake and crypto with its own versioned message set.

## Evidence

- Electron sources: `src/main/link/*`, `src/shared/link-protocol.ts`,
  `docs/ceteris-link-protocol.md` (dev-build checkout, read only).
- Loopback tests in `ceteris/link/host/tests.rs`: attach, live output, input,
  resize, commands, resume from the ring after a drop, a fresh screen past the
  ring, wrong token, closed pane.

## Decision

- Wire: Electron's handshake field names plus `messageSet`
  (`ceteris-next/1`), which is also bound into the HKDF info. An Electron peer
  is recognised by the missing field: a host answers `handshake-error` with
  code `version-mismatch`, a client reports "the peer runs the Electron
  Ceteris". Terminal bytes travel as latin1 strings so deflate sees the raw
  stream.
- Host streams bytes, not screens. `pebrel_terminal`'s event loop got an
  output tap called under the terminal lock; `ceteris/link/panes.rs` keeps a
  1 MiB ring per pane while hosting. Offsets count every byte, so a resume
  replays exactly what is missing; past the ring the host renders the grid as
  VT bytes (`screen.rs`). The same rule is the output flow control: a writer
  blocked by a slow socket pulls from the ring later or sends a screen.
- Host tabs and commands go through the Runtime API over loopback
  (`runtime_api/ceteris_link.rs`), so validation and UI thread dispatch keep
  one authority. Clients may call only `tab.new`, `tab.close`, `tab.rename`,
  `pane.split`, `pane.close`, `pane.zoom`.
- Client panes are ordinary terminal views with a `TerminalLaunch::Link`
  transport modelled on the serial session: bytes parse locally, so
  selection, scrollback and search are local.
- A view is a window. Host windows hold only that host's remote tabs (one per
  pane); switching views shows the target window and hides the current one.

## Rejected alternatives

- Filtering tabs inside one window by view: Pebrel's tab strip places rows by
  tab index, session save and the runtime snapshot iterate all tabs; every one
  would need a filter.
- Screen deltas like the phone bridge: the client would lose local scrollback,
  selection and its own input encoding.
- Interoperating with Electron hosts: would need the Electron IPC message set.

## Consequences

- Remote tabs are never saved in `session.json` and never re-hosted (no
  chains); `connections::is_remote` marks them.
- Split layouts of host tabs show as one tab per pane.
- In the alternate screen a fresh screen carries only that screen.
- SSH and serial panes on the host are listed but not streamable (no PTY tap).

## Validation

`cargo test -p pebrel --bin ceteris --features pebrel/gpui-test-support -- ceteris::link`
and `cargo test -p pebrel-settings link`.

## Supersedes

None.

## Revisit when

The user wants Electron interoperability, split mirroring, or streaming of SSH
panes on the host.
