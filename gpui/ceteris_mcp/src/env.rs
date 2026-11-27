//! Environment names the app sets in every local pane, and how this binary reads them.
//!
//! The app exports these through `pebrel_app/src/agent_env.rs` (pane id) and
//! `pebrel_app/src/runtime_api/server.rs` (`apply_child_endpoint`: endpoint and port
//! file). The names are the ones the app sets today. The rebrand renames them in the
//! app; rename them here in the same commit, since nothing else ties the two together.
//!
//! Do not add fallbacks to other names here: a pane either carries the current names
//! or it is not a pane of this app.

use std::path::PathBuf;

/// The pane the agent runs in. Pane ids are unique within one app process.
pub const PANE_ENV: &str = "PEBREL_PANE_ID";
/// `resident` (read the port file on every call) or `<port> <token>` (a private instance).
pub const ENDPOINT_ENV: &str = "PEBREL_RUNTIME_ENDPOINT";
/// Absolute path of the resident instance's `runtime.port` discovery file.
pub const PORT_FILE_ENV: &str = "PEBREL_RUNTIME_PORT_FILE";

const RESIDENT: &str = "resident";

/// Where the runtime listens, as the pane's environment describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EndpointSource {
    /// Read `port token` from this file on every request, so a restarted app is found.
    PortFile(PathBuf),
    /// A private instance pinned its own address.
    Fixed { port: u16, token: String },
}

/// What this process knows about the pane it runs in. `None` outside the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneContext {
    pub pane_id: u64,
    pub endpoint: EndpointSource,
}

impl PaneContext {
    /// Reads the pane context through `lookup` (the process env in production).
    ///
    /// Returns `Ok(None)` when the pane id or endpoint is missing: the process is not
    /// running in a pane of this app, and the server offers no tools.
    ///
    /// # Errors
    /// A present but malformed value: the app and this binary disagree on the format,
    /// which needs a matching install rather than a silent "not in Ceteris".
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, String> {
        let (Some(pane), Some(endpoint)) = (lookup(PANE_ENV), lookup(ENDPOINT_ENV)) else {
            return Ok(None);
        };
        let pane_id = pane.trim().parse::<u64>().map_err(|_| {
            format!(
                "{PANE_ENV}={pane:?} is not a pane number. The ceteris-tabs plugin does not match \
                 this Ceteris; reinstall the plugin that ships with it."
            )
        })?;
        let endpoint = if endpoint == RESIDENT {
            let file = lookup(PORT_FILE_ENV).ok_or_else(|| {
                format!(
                    "{ENDPOINT_ENV}=resident but {PORT_FILE_ENV} is not set. This Ceteris is \
                     older than the ceteris-tabs plugin; update Ceteris or open a new tab."
                )
            })?;
            EndpointSource::PortFile(PathBuf::from(file))
        } else {
            let (port, token) = parse_endpoint(&endpoint).ok_or_else(|| {
                format!("{ENDPOINT_ENV} is neither `resident` nor `<port> <token>`")
            })?;
            EndpointSource::Fixed { port, token }
        };
        Ok(Some(Self { pane_id, endpoint }))
    }

    pub fn from_process_env() -> Result<Option<Self>, String> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }
}

/// Parses `<port> <token>` the way the app writes `runtime.port`: a non-zero port and a
/// 32 character hex token.
pub fn parse_endpoint(data: &str) -> Option<(u16, String)> {
    let mut parts = data.split_whitespace();
    let port: u16 = parts.next()?.parse().ok()?;
    let token = parts.next()?;
    if port == 0 || token.len() != 32 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Some((port, token.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn context(vars: &[(&str, &str)]) -> Result<Option<PaneContext>, String> {
        let map: HashMap<String, String> =
            vars.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        PaneContext::from_lookup(|name| map.get(name).cloned())
    }

    const TOKEN: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn outside_a_pane_there_is_no_context() {
        assert_eq!(context(&[]).unwrap(), None);
        assert_eq!(context(&[(PANE_ENV, "3")]).unwrap(), None);
        assert_eq!(context(&[(ENDPOINT_ENV, RESIDENT)]).unwrap(), None);
    }

    #[test]
    fn resident_endpoint_reads_the_port_file_path() {
        let got = context(&[
            (PANE_ENV, "4294967297"),
            (ENDPOINT_ENV, RESIDENT),
            (PORT_FILE_ENV, "C:/data/runtime.port"),
        ])
        .unwrap()
        .unwrap();
        assert_eq!(got.pane_id, 4_294_967_297);
        assert_eq!(got.endpoint, EndpointSource::PortFile("C:/data/runtime.port".into()));
    }

    #[test]
    fn fixed_endpoint_is_parsed_and_checked() {
        let fixed = format!("41234 {TOKEN}");
        let got = context(&[(PANE_ENV, "7"), (ENDPOINT_ENV, &fixed)]).unwrap().unwrap();
        assert_eq!(got.endpoint, EndpointSource::Fixed { port: 41234, token: TOKEN.into() });
        assert!(context(&[(PANE_ENV, "7"), (ENDPOINT_ENV, "0 abc")]).is_err());
    }

    #[test]
    fn malformed_values_fail_loud() {
        assert!(context(&[(PANE_ENV, "x"), (ENDPOINT_ENV, RESIDENT)]).is_err());
        assert!(context(&[(PANE_ENV, "1"), (ENDPOINT_ENV, RESIDENT)]).is_err());
    }
}
