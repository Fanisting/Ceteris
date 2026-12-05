//! The connection test behind Settings, Ceteris Link, Test (ADR-055).
//!
//! Connected: 20 pings 100 ms apart (median, p95, jitter, loss), a 1 MB
//! download and upload probe timed against the fastest round trip, whether
//! deflate is on, the Tailscale path, and the remote tabs with the most
//! output in the last five minutes (`output_stats.rs`). Not connected: a bare TCP connect
//! to the port (no handshake) and the Tailscale path.
//!
//! Runs on its own thread for about five seconds; never on the UI thread.

use std::net::{TcpStream, ToSocketAddrs};
use std::process::Command;
use std::time::{Duration, Instant};

use base64::Engine as _;

use super::client::Connection;
use super::message::FEATURE_DEFLATE;
use super::output_stats::PaneTraffic;

const PINGS: u64 = 20;
const PROBE_BYTES: u32 = 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Path {
    Direct,
    Relay(String),
    /// No Tailscale CLI, or the host is not a Tailscale peer.
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RoundTrips {
    pub median_ms: f64,
    pub p95_ms: f64,
    pub jitter_ms: f64,
    pub lost: u64,
    pub count: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TestReport {
    pub path: Path,
    /// `Ok` for a reachable port when not connected; `None` when connected.
    pub port: Option<Result<(), String>>,
    pub round_trips: Option<RoundTrips>,
    /// Bytes per second.
    pub download: Option<f64>,
    pub upload: Option<f64>,
    /// Whether messages are deflated; `None` when not connected.
    pub compression: Option<bool>,
    /// Remote panes with the most output in the last five minutes.
    pub busiest: Vec<PaneTraffic>,
}

/// Median, 95th percentile and mean absolute difference of consecutive
/// samples (jitter, as RFC 3550 smooths it).
pub(crate) fn round_trip_stats(samples: &[f64], sent: u64) -> RoundTrips {
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let pick = |q: f64| {
        if sorted.is_empty() {
            0.0
        } else {
            sorted[((sorted.len() - 1) as f64 * q).round() as usize]
        }
    };
    let jitter = if samples.len() < 2 {
        0.0
    } else {
        samples.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f64>() / (samples.len() - 1) as f64
    };
    RoundTrips {
        median_ms: pick(0.5),
        p95_ms: pick(0.95),
        jitter_ms: jitter,
        lost: sent.saturating_sub(samples.len() as u64),
        count: sent,
    }
}

/// Runs the test against `host:port`, through `connection` when connected.
pub(crate) fn run(host: &str, port: u16, connection: Option<&Connection>) -> Result<TestReport, String> {
    let path = tailscale_path(host);
    let Some(connection) = connection else {
        return Ok(TestReport {
            path,
            port: Some(port_check(host, port)),
            round_trips: None,
            download: None,
            upload: None,
            compression: None,
            busiest: Vec::new(),
        });
    };
    let mut samples = Vec::new();
    for n in 0..PINGS {
        let t = u64::MAX - n;
        let start = Instant::now();
        let Some(pong) = connection.ping(t) else { return Err("the connection dropped during the test".into()) };
        if let Ok(at) = pong.recv_timeout(Duration::from_secs(2)) {
            samples.push(at.duration_since(start).as_secs_f64() * 1000.0);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let round_trips = round_trip_stats(&samples, PINGS);
    let floor = samples.iter().copied().fold(f64::INFINITY, f64::min);
    let floor = if floor.is_finite() { floor / 1000.0 } else { 0.0 };
    let rate = |chars: u64, seconds: f64| (chars as f64 * 3.0 / 4.0) / (seconds - floor).max(0.001);
    let start = Instant::now();
    let download = connection
        .probe_download(1, PROBE_BYTES)
        .and_then(|done| done.recv_timeout(Duration::from_secs(30)).ok())
        .map(|(chars, at)| rate(chars, at.duration_since(start).as_secs_f64()));
    let chunk = base64::engine::general_purpose::STANDARD.encode(vec![0x5a_u8; 48 * 1024]);
    let chunks = vec![chunk; (PROBE_BYTES as usize) / (48 * 1024)];
    let start = Instant::now();
    let upload = connection
        .probe_upload(2, chunks)
        .and_then(|done| done.recv_timeout(Duration::from_secs(30)).ok())
        .map(|(chars, at)| rate(chars, at.duration_since(start).as_secs_f64()));
    Ok(TestReport {
        path,
        port: None,
        round_trips: Some(round_trips),
        download,
        upload,
        compression: Some(connection.host_has(FEATURE_DEFLATE)),
        busiest: connection.busiest(5),
    })
}

fn port_check(host: &str, port: u16) -> Result<(), String> {
    let address = (host, port)
        .to_socket_addrs()
        .map_err(|error| format!("{host} does not resolve: {error}"))?
        .next()
        .ok_or_else(|| format!("{host} has no address"))?;
    TcpStream::connect_timeout(&address, Duration::from_secs(5))
        .map(drop)
        .map_err(|error| error.to_string())
}

/// Reads `tailscale status --json` and finds the peer for `host`.
fn tailscale_path(host: &str) -> Path {
    let mut command = Command::new("tailscale");
    command.args(["status", "--json"]);
    crate::platform::process::hidden_command(&mut command);
    let Ok(output) = command.output() else { return Path::Unknown };
    if !output.status.success() {
        return Path::Unknown;
    }
    let Ok(status) = serde_json::from_slice::<serde_json::Value>(&output.stdout) else {
        return Path::Unknown;
    };
    peer_path(&status, host)
}

/// The path to the peer matching `host` by Tailscale IP, host name or DNS name.
pub(crate) fn peer_path(status: &serde_json::Value, host: &str) -> Path {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let Some(peers) = status["Peer"].as_object() else { return Path::Unknown };
    for peer in peers.values() {
        let ips = peer["TailscaleIPs"].as_array().into_iter().flatten().filter_map(|ip| ip.as_str());
        let named = |key: &str| {
            peer[key].as_str().is_some_and(|name| {
                let name = name.trim_end_matches('.').to_ascii_lowercase();
                name == host || name.split('.').next() == Some(host.as_str())
            })
        };
        if ips.into_iter().any(|ip| ip == host) || named("HostName") || named("DNSName") {
            return match peer["CurAddr"].as_str() {
                Some(address) if !address.is_empty() => Path::Direct,
                _ => Path::Relay(peer["Relay"].as_str().unwrap_or("?").to_owned()),
            };
        }
    }
    Path::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_report_median_tail_jitter_and_loss() {
        let stats = round_trip_stats(&[10.0, 20.0, 10.0, 30.0], 5);
        assert_eq!(stats.median_ms, 20.0);
        assert_eq!(stats.p95_ms, 30.0);
        assert!((stats.jitter_ms - 40.0 / 3.0).abs() < 1e-9);
        assert_eq!((stats.lost, stats.count), (1, 5));
        assert_eq!(round_trip_stats(&[], 3).lost, 3);
    }

    #[test]
    fn a_peer_with_an_address_is_direct_and_without_is_relayed() {
        let status = serde_json::json!({"Peer": {
            "a": {"TailscaleIPs": ["100.64.0.5"], "HostName": "work-pc", "DNSName": "work-pc.tail.ts.net.", "CurAddr": "1.2.3.4:41641", "Relay": "tok"},
            "b": {"TailscaleIPs": ["100.64.0.6"], "HostName": "laptop", "DNSName": "laptop.tail.ts.net.", "CurAddr": "", "Relay": "fra"}
        }});
        assert_eq!(peer_path(&status, "100.64.0.5"), Path::Direct);
        assert_eq!(peer_path(&status, "work-pc"), Path::Direct);
        assert_eq!(peer_path(&status, "laptop.tail.ts.net"), Path::Relay("fra".into()));
        assert_eq!(peer_path(&status, "elsewhere"), Path::Unknown);
    }

    #[test]
    fn a_closed_port_reports_the_error() {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert!(port_check("127.0.0.1", port).is_err());
        let open = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        assert!(port_check("127.0.0.1", open.local_addr().unwrap().port()).is_ok());
    }
}
