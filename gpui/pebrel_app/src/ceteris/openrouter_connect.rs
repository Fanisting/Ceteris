//! "Connect OpenRouter" for next prompt suggestions (`next-prompt`, ADR-025,
//! Electron `M:openrouter-connect.ts`): OAuth PKCE in the browser.
//!
//! 1. A one shot HTTP listener on `127.0.0.1:<random port>`.
//! 2. The browser opens `https://openrouter.ai/auth?callback_url=...&
//!    code_challenge=<S256>&code_challenge_method=S256`.
//! 3. OpenRouter redirects to the listener with `?code=...`.
//! 4. `POST /api/v1/auth/keys` trades the code and verifier for a key.
//!
//! The key goes only to Pebrel's provider store (Windows Credential Manager
//! under `CeterisNext/AI/<provider id>`); it is sent only to OpenRouter.
//! Blocking; run [`connect`] on the background executor.

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use base64::Engine as _;
use sha2::Digest as _;

pub(crate) const AUTH_URL: &str = "https://openrouter.ai/auth";
pub(crate) const KEYS_URL: &str = "https://openrouter.ai/api/v1/auth/keys";
/// How long the browser sign in may take.
pub(crate) const WAIT: Duration = Duration::from_secs(5 * 60);

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// A fresh PKCE verifier and its S256 challenge.
///
/// # Errors
/// The OS random source failed.
pub(crate) fn pkce() -> Result<(String, String), String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|e| format!("OpenRouter sign in: OS random failed ({e})"))?;
    let verifier = b64(&bytes);
    let challenge = b64(&sha2::Sha256::digest(verifier.as_bytes()));
    Ok((verifier, challenge))
}

pub(crate) fn auth_url(callback: &str, challenge: &str) -> String {
    let encode = |s: &str| -> String {
        s.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    (b as char).to_string()
                },
                _ => format!("%{b:02X}"),
            })
            .collect()
    };
    format!(
        "{AUTH_URL}?callback_url={}&code_challenge={challenge}&code_challenge_method=S256",
        encode(callback)
    )
}

/// The `code` of a callback request line (`GET /?code=abc HTTP/1.1`).
pub(crate) fn code_from_request(line: &str) -> Option<String> {
    let target = line.split_whitespace().nth(1)?;
    let query = target.split_once('?')?.1;
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == "code")
        .map(|(_, value)| value.to_owned())
        .filter(|code| {
            !code.is_empty() && code.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        })
}

/// The key in OpenRouter's reply `{ "key": "sk-or-..." }`.
pub(crate) fn key_from_reply(reply: &serde_json::Value) -> Option<String> {
    reply.get("key")?.as_str().filter(|key| !key.is_empty()).map(str::to_owned)
}

/// Listens for the browser, then trades the code for a key. `open` gets
/// the sign in URL to show in the browser.
///
/// # Errors
/// No port, the browser did not come back within [`WAIT`], or OpenRouter
/// refused the code; each message says what to try.
pub(crate) fn connect(open: impl FnOnce(String)) -> Result<String, String> {
    let (verifier, challenge) = pkce()?;
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("OpenRouter sign in: no local port ({e}); check the firewall"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    open(auth_url(&format!("http://localhost:{port}/"), &challenge));
    let started = Instant::now();
    let code = loop {
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream.set_nonblocking(false).map_err(|e| e.to_string())?;
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .map_err(|e| e.to_string())?;
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).map_err(|e| e.to_string())?;
                let code = code_from_request(&line);
                let body = if code.is_some() {
                    "Ceteris is connected to OpenRouter. You can close this tab."
                } else {
                    "No sign in code arrived. Go back to Ceteris and try again."
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                // A favicon or other request without a code: keep waiting.
                if let Some(code) = code {
                    break code;
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                if started.elapsed() > WAIT {
                    return Err("OpenRouter sign in timed out after 5 minutes; try again".into());
                }
                std::thread::sleep(Duration::from_millis(200));
            },
            Err(error) => {
                return Err(format!("OpenRouter sign in: local listener failed ({error})"));
            },
        }
    };
    let agent = ureq::config::Config::builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .new_agent();
    let reply: serde_json::Value = agent
        .post(KEYS_URL)
        .header("User-Agent", "Ceteris")
        .send_json(serde_json::json!({
            "code": code,
            "code_verifier": verifier,
            "code_challenge_method": "S256",
        }))
        .map_err(|e| format!("OpenRouter refused the sign in code ({e}); try again"))?
        .body_mut()
        .read_json()
        .map_err(|e| format!("OpenRouter key reply is not JSON ({e})"))?;
    key_from_reply(&reply).ok_or_else(|| "OpenRouter replied without a key; try again".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_is_s256_of_the_verifier() {
        let (verifier, challenge) = pkce().unwrap();
        assert_eq!(verifier.len(), 43);
        assert_eq!(challenge, b64(&sha2::Sha256::digest(verifier.as_bytes())));
        // RFC 7636 appendix B.
        assert_eq!(
            b64(&sha2::Sha256::digest(b"dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk")),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn urls_and_callbacks_parse() {
        let url = auth_url("http://localhost:4000/", "abc");
        assert!(url.starts_with(
            "https://openrouter.ai/auth?callback_url=http%3A%2F%2Flocalhost%3A4000%2F&"
        ));
        assert_eq!(code_from_request("GET /?code=a1-b_2 HTTP/1.1").as_deref(), Some("a1-b_2"));
        assert_eq!(code_from_request("GET /favicon.ico HTTP/1.1"), None);
        assert_eq!(code_from_request("GET /?code=<script> HTTP/1.1"), None);
        assert_eq!(
            key_from_reply(&serde_json::json!({"key": "sk-or-1"})).as_deref(),
            Some("sk-or-1")
        );
        assert_eq!(key_from_reply(&serde_json::json!({"error": "x"})), None);
    }
}
