# Ceteris Link (agents w4-link, w8-link; branch gpui/link)

Feature ids: link-core, link-views, link-resume, type-ahead, link-local-ui, link-test, image-paste (Link part), remote-setup-guide (badge part), link-notify-local, link-host-prereqs.

User decision (2026-11-28): new to new only. The wire keeps Electron's Link v2 handshake and crypto with its own message set `ceteris-next/1`; an Electron peer is refused with a readable error. Design and rejected alternatives: `gpui/architecture/notes/pebrel_app/ceteris/link/2026-11-29-ceteris-link-next.md`.

## Layout

| Where | What |
|---|---|
| `pebrel_app/src/ceteris/link/` | Wire and logic, no GPUI: `frame`, `crypto`, `handshake`, `message` (codec, deflate), `ring`, `liveness`, `panes` (host side output tap and rings, PTY and SSH panes), `screen` (grid to VT bytes), `host`, `client`, `connections`, `remote_pane` (client side terminal session), `mirror` (host splits), `notices`, `test_runner`, `output_stats` (busiest tabs), `type_ahead`, `local_echo` |
| `pebrel_app/src/gpui_shell/ceteris/` | `link_service` (host, connections, host windows, view switching, image staging on the host), `link_badge` (title bar badge and menu), `link_banner` (host window banner and wait loader), `link_settings` (settings rows, test card), `link_notify` |
| `pebrel_app/src/gpui_shell/workspace/ceteris_link.rs`, `windowing/ceteris_link.rs` | Host window tab sync, "+" on the host, window swap |
| `pebrel_app/src/gpui_shell/terminal/view/ceteris_link.rs` | Type ahead, local echo, pills (sending lines, uploading the image), local selection |
| `pebrel_app/src/gpui_shell/terminal/view/image_paste/ceteris_link.rs` | Image paste: the client sends, the host stages |
| `pebrel_app/src/runtime_api/ceteris_link.rs` | Loopback Runtime API feed and calls for the host |
| `pebrel_settings/src/ceteris/link.rs` | Settings: host switch, bind, port, token, saved hosts |
| `pebrel_terminal/src/event_loop.rs` | `OutputTap`: PTY bytes under the terminal lock |

Small hook edits in hotspots: `session.rs` (register PTY and SSH panes, `spawn_link`), `ssh_session/lifecycle.rs` and `spawn.rs` (SSH output tap), `startup.rs` and `launch.rs` (`TerminalLaunch::Link`), `workspace.rs` (`add_terminal` early return, module line), `render.rs` (banner layer), `sidebar.rs` and `top_tabs.rs` (badge), `session_recovery.rs` (skip remote tabs), `ceteris_prompting.rs` (filter and overlay), `image_paste.rs` (Link branch), `pointer.rs` (mouse decision), `encrypted_backup.rs` (drop Link secrets), `remote_picker.rs` (`server_labels`), `gpui_shell/mod.rs` (init).

## Status

| Feature | Status | Notes |
|---|---|---|
| link-core | done | Host: bind auto (Tailscale 100.x else loopback), loopback, LAN, port (default 38797; Electron uses 38787 to 38789), token generated on first enable and regenerable, client list with kick, max 8 clients. Client: saved hosts with auto connect, connect and disconnect. Tabs from Runtime API snapshots, splits mirrored; commands `tab.new`, `tab.close`, `tab.rename`, `pane.split`, `pane.close`, `pane.zoom`. PTY panes and (since w8) SSH panes stream; serial panes do not. |
| link-views | done | Badge in both title bar layouts; its menu is hosted by the workspace (`link_badge::render_menu`), not a `dropdown_menu` popover, because a popover asks for an animation frame on every mount and broke the spinner frame tests. Menu as Electron `view-menu.ts`: views (Local, connected hosts), then hosts to connect and saved SSH servers (picking one switches the sidebar to Remote), then Add a Link host (settings), Add a remote folder (picker), the setup guide, Link settings. Inside a host view only the views. The badge says SSH while the sidebar shows remote folders. Host windows: banner with the shape loader while connecting or reconnecting, "Link slow" pill, centred loader while no tab arrived yet, "{host} has no open tabs". |
| link-resume | done | Heartbeat 5 s, slow 3 s after ping or 1 s after input, dead at 15 s, backoff 0.5 s doubling to 30 s with jitter. 1 MiB ring per pane; resume replays exactly the missing bytes, else a fresh screen. `CETERIS_LINK_DELAY_MS` adds latency to everything the client sends (testing only). |
| type-ahead | done | Rule for rule port with its tests; held text at the cursor, wrapped by cells, growing upward; Enter sends text then Enter after 150 ms; long paste goes at once with the "Sending N lines" pill until the agent draws its marker. |
| link-local-ui | done | Local echo for shell panes (no agent, no alternate screen) with Electron's trust rules. This protocol has no per key ack, so a key may take 400 ms plus the last heartbeat round trip to echo before trust is withdrawn. Selection, scrollback and search local; plain drag selects, Alt passes clicks; queued input batches. |
| link-test | done | Test button and card: path (tailscale status), 20 pings median/p95/jitter/loss, 1 MB down and up, compression as negotiated, busiest remote tabs of the last 5 min (total, largest burst, full redraws, replays; heavy ones flagged) with advice. Not connected: bare port check plus path. |
| image-paste (Link) | done | Feature `paste-image`. Client: PNG, or JPEG q90 over 5 MB, base64 in a `paste-image` message; "Uploading the image" pill after 150 ms; the path is typed as a paste, no Enter. Host: the pane's own view saves it where its own paste goes (temp file, WSL path, SFTP upload for SSH) and keeps it in the pane's 128 MiB budget and cleanup. A host without the feature gives a readable error. |
| remote-setup-guide | done (badge part) | The badge menu always has the setup guide entry (as Electron's `view-menu.ts`: the badge always opens its menu). The one time question comes from the sidebar Remote segment; the guide is w4-remote's `remote_setup.rs`. |
| link-notify-local | done | Done and needs-you notices from host task state, following the local switch, quiet while the host window is in front. |
| link-host-prereqs | done | Version and message set checked in the handshake; features (`deflate`, `probe`, `paste-image`) negotiated. |

## Tests

* `cargo test -p pebrel --bin ceteris --features gpui-test-support -- link`: 168 passed (2026-12-04). New in w8: image paste round trip through a real host and client (`host/tests.rs`), output stats (5), local echo (7), banner states (2).
* Full `cargo test -p pebrel --bin ceteris --features gpui-test-support` after merging f65e063 (2026-12-05): 3702 passed, 0 failed, on two runs. `i18n_contract`: 24 passed. Regression test `title_bar_link_badge_asks_for_no_frames_when_it_mounts_again` (terminal_activity).
* Sandbox (2026-12-04, `D:/cgpui/link-tmp/link-run.ps1`: two `--new-instance` app runs with temp config dirs, loopback port 38991, `CETERIS_LINK_QA_VIEW=h1`, `CETERIS_LINK_DELAY_MS=600`): the client switched to the host view and streamed the host's PowerShell tab; typing on the client reached the host; local echo drew `bcd` 150 ms after typing, before the delayed echo (`D:/cgpui/shots/link-w8-local-echo.png`); the "Link slow" pill showed; the badge menu in a host view lists only Local and the host (`D:/cgpui/shots/link-w8-host-view-menu.png`). The sandbox found and fixed a panic (the badge read its workspace during render) and cursor overlays drawn one padding off (this also fixes the type ahead text position).

## Missing or untested

* Type ahead and the paste pills were not exercised in a sandbox: they need a real agent prompt, which the sandbox rules forbid. Unit tests cover the rules.
* Image paste was tested through the wire (a unit test with a fake stager), not with a real clipboard image in the app; the host side SFTP path reuses w4-remote's upload.
* SSH pane streaming is untested against a live server.
* Serial panes still do not stream.
* The connection test card and the setup question from the badge were not clicked in the sandbox.

## Decisions for the user

* `CETERIS_LINK_DELAY_MS` is honoured in every build because the GPUI build has no stable, beta and dev channels yet. Gate it once channels exist?
