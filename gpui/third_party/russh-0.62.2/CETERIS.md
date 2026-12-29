# russh 0.62.2 with gssapi-with-mic

This is the crates.io release of russh 0.62.2 (Apache-2.0, https://github.com/warp-tech/russh)
with one addition: the client can log in with `gssapi-with-mic` (RFC 4462, section 3), which
servers that need Kerberos ask for. russh has no public way to add a login method.

What changed:

* `src/msg.rs`: the message numbers.
* `src/auth.rs`: `MethodKind::GssapiWithMic`, `Method::GssapiWithMic` and the `GssapiContext`
  trait. The library that talks to Kerberos stays outside russh.
* `src/client/`: `Handle::authenticate_gssapi_with_mic` and the messages behind it.
* `src/server/`: just enough of the server half for loopback tests, behind the
  `_gssapi_server` feature. Release builds do not enable it.
* `Cargo.toml`: examples, integration tests, benches and dev-dependencies are left out.

Each changed file says so on its first line. To move to a newer russh, copy the new release here
and apply the same changes, or drop this folder if upstream gains the method.
