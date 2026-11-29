# Ceteris Link (agent w4-link, branch gpui/link)

Feature ids: link-core, link-views, link-resume, type-ahead, link-local-ui, link-test, link-notify-local, link-host-prereqs.

User decision (2026-11-28): new to new only. The wire keeps Electron's Link v2 handshake and crypto with its own message set `ceteris-next/1`; an Electron peer is refused with a readable error. Design and rejected alternatives: `gpui/architecture/notes/pebrel_app/ceteris/link/2026-11-29-ceteris-link-next.md`.

## Layout

| Where | What |
|---|---|
| `pebrel_app/src/ceteris/link/` | Wire and logic, no GPUI: `frame`, `crypto`, `handshake`, `message` (codec, deflate), `ring`, `liveness`, `panes` (host side PTY output tap and rings), `screen` (grid to VT bytes), `host`, `client`, `connections`, `remote_pane` (client side terminal session), `notices`, `test_runner`, `type_ahead` |
| `pebrel_app/src/gpui_shell/ceteris/` | `link_service` (host, connections, host windows, view switching), `link_badge` (title bar badge and menu), `link_settings` (settings rows, test card), `link_notify` |
| `pebrel_app/src/gpui_shell/workspace/ceteris_link.rs`, `windowing/ceteris_link.rs` | Host window tab sync, "+" on the host, window swap |
| `pebrel_app/src/gpui_shell/terminal/view/ceteris_link.rs` | Type ahead and local selection in the terminal view |
| `pebrel_app/src/runtime_api/ceteris_link.rs` | Loopback Runtime API feed and calls for the host |
| `pebrel_settings/src/ceteris/link.rs` | Settings: host switch, bind, port, token, saved hosts |
| `pebrel_terminal/src/event_loop.rs` | `OutputTap`: PTY bytes under the terminal lock |

Small hook edits in hotspots: `session.rs` (register panes, `spawn_link`), `startup.rs` and `launch.rs` (`TerminalLaunch::Link`), `workspace.rs` (`add_terminal` early return, module line), `session_recovery.rs` (skip remote tabs), `sidebar.rs` and `top_tabs.rs` (badge), `ceteris_prompting.rs` (filter and overlay), `pointer.rs` (mouse decision), `encrypted_backup.rs` (drop Link secrets), `gpui_shell/mod.rs` (init).

## Status

| Feature | Status | Notes |
|---|---|---|
| link-core | partial | Host: bind auto (Tailscale 100.x else loopback), loopback, LAN, port (default 38797, Electron uses 38787 to 38789), token generated on first enable and regenerable, client list with kick, max 8 clients. Client: saved hosts with auto connect, connect and disconnect. Tabs come from Runtime API snapshots; commands limited to `tab.new`, `tab.close`, `tab.rename`, `pane.split`, `pane.close`, `pane.zoom`. Missing: split layouts mirrored (one tab per host pane), SSH and serial panes on the host are listed but not streamable, image paste (ADR-062). |
| link-views | partial | Badge in both title bar layouts; menu: Local, saved hosts with state, Link settings. A host view is its own window; switching shows it and hides the current one. Reconnecting and Link slow show in the badge. Missing: Tailscale and SSH entries in the menu, tutorial, shape loader banner. |
| link-resume | done | Heartbeat 5 s, laggy 3 s after ping or 1 s after input, dead at 15 s, backoff 0.5 s doubling to 30 s with jitter. 1 MiB ring per pane; resume replays exactly the missing bytes, else a fresh screen. Missing: `CETERIS_LINK_DELAY_MS`. |
| type-ahead | partial | State machine ported rule for rule with its tests; held text drawn at the cursor, wrapped by cells, growing upward; Enter sends text then Enter after 150 ms; long paste goes at once. Missing: the "Sending N lines" pill. |
| link-local-ui | partial | Selection, scrollback and search are local (bytes parse on the client); plain drag selects, Alt passes clicks; queued input (wheel steps) batches into one message. Missing: local echo prediction for shell tabs. |
| link-test | partial | Test button and result card: path (tailscale status), 20 pings median/p95/jitter/loss, 1 MB down and up, compression. Not connected: bare port check. Missing: busiest tabs table. |
| link-notify-local | done | Done and needs-you notices from host task state, following the local switch, quiet while the host window is in front. |
| link-host-prereqs | done | Version and message set checked in the handshake; features (`deflate`, `probe`) negotiated. |
