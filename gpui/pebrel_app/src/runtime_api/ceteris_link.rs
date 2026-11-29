//! What the Ceteris Link host needs from the Runtime API, as an in-process
//! loopback client like the CLI and the phone bridge: a feed of runtime
//! snapshots and single calls.
//!
//! Going through the loopback server keeps one authority for validation, UI
//! thread dispatch and replies; the Link host adds no second path into the
//! workspace. Do not add Link policy here (the method allowlist lives in
//! `ceteris/link/host.rs`).

use super::*;
use std::io;
use std::sync::atomic::AtomicBool;

/// Largest snapshot line accepted from the local runtime.
const MAX_SNAPSHOT_LINE: usize = 8 * 1024 * 1024;

/// Calls one Runtime API method and returns its `result`.
pub(crate) fn call(method: &str, params: Value, timeout: Duration) -> Result<Value, ApiError> {
    let response = cli::request_once_bounded(method, params, timeout)?;
    match (response.ok, response.result, response.error) {
        (true, Some(result), _) => Ok(result),
        (_, _, Some(error)) => Err(error),
        _ => Err(ApiError::new("runtime_transport", format!("{method}: empty response"))),
    }
}

/// Streams runtime snapshots to `on_snapshot` until `stop` is set, the
/// runtime goes away (an error), or `on_snapshot` returns false. Blocks the
/// calling thread; run it on its own.
pub(crate) fn follow_snapshots(
    stop: &AtomicBool,
    mut on_snapshot: impl FnMut(RuntimeSnapshot) -> bool,
) -> io::Result<()> {
    let endpoint = read_endpoint().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "Link host: no runtime endpoint in this process; the Runtime API server did not \
             start. Check the log for RuntimeServer errors.",
        )
    })?;
    let mut stream = TcpStream::connect_timeout(&endpoint_addr(&endpoint), Duration::from_secs(5))?;
    stream.set_nodelay(true)?;
    let request = ApiRequest::new(endpoint.token.clone(), "events.subscribe", json!({}));
    let mut line = serde_json::to_vec(&request).map_err(io::Error::other)?;
    line.push(b'\n');
    stream.write_all(&line)?;
    // A short read timeout lets the loop notice `stop` while the runtime is idle.
    stream.set_read_timeout(Some(Duration::from_millis(500)))?;
    let mut reader = BufReader::new(stream);
    let mut buffer = Vec::new();
    let mut answered = false;
    while !stop.load(Ordering::Acquire) {
        match reader.read_until(b'\n', &mut buffer) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Link host: the runtime closed the snapshot feed",
                ));
            },
            Ok(_) if buffer.ends_with(b"\n") => {},
            Ok(_) => continue,
            Err(error)
                if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) =>
            {
                if buffer.len() > MAX_SNAPSHOT_LINE {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "snapshot line too long"));
                }
                continue;
            },
            Err(error) => return Err(error),
        }
        let frame = std::mem::take(&mut buffer);
        if !answered {
            let response: ApiResponse = serde_json::from_slice(&frame).map_err(io::Error::other)?;
            if !response.ok {
                return Err(io::Error::other(format!(
                    "Link host: events.subscribe refused: {:?}",
                    response.error
                )));
            }
            answered = true;
            continue;
        }
        let event: ApiEvent = serde_json::from_slice(&frame).map_err(io::Error::other)?;
        if !on_snapshot(event.data) {
            return Ok(());
        }
    }
    Ok(())
}
