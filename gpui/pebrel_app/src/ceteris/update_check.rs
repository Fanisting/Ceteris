//! New Ceteris version notice (Ceteris feature `ceteris-update-check`,
//! ADR-018): read the latest GitHub release of Fanisting/Ceteris shortly
//! after start and every 6 hours, and tell the UI when it is newer.
//!
//! Notice only, in the app: never download, never install, never an OS
//! notification (Ceteris red lines). Pebrel's own updater was removed by the
//! foundation; do not bring it back here.
//!
//! Blocking network calls; run them on a background thread.

use std::time::Duration;

pub(crate) const RELEASES_API: &str =
    "https://api.github.com/repos/Fanisting/Ceteris/releases/latest";
pub(crate) const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// First check after start, so startup work is not slowed.
pub(crate) const FIRST_CHECK_AFTER: Duration = Duration::from_secs(20);

/// The version this build compares against releases.
pub(crate) fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Version {
    numbers: [u64; 3],
    prerelease: Option<String>,
}

fn parse_version(text: &str) -> Option<Version> {
    let text = text.trim();
    let text = text.strip_prefix('v').unwrap_or(text);
    let text = text.split_once('+').map_or(text, |(core, _)| core);
    let (core, prerelease) = match text.split_once('-') {
        Some((core, pre)) if !pre.is_empty() => (core, Some(pre.to_owned())),
        Some(_) => return None,
        None => (text, None),
    };
    let mut numbers = [0u64; 3];
    let parts: Vec<&str> = core.split('.').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    for (slot, part) in numbers.iter_mut().zip(&parts) {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *slot = part.parse().ok()?;
    }
    Some(Version { numbers, prerelease })
}

/// Orders two versions like `1.2.3` or `v1.2.3-beta.1`; a release sorts
/// after its prereleases.
///
/// # Errors
/// Either text is not such a version.
pub(crate) fn compare_versions(a: &str, b: &str) -> Result<std::cmp::Ordering, String> {
    let (Some(left), Some(right)) = (parse_version(a), parse_version(b)) else {
        return Err(format!(
            "cannot compare versions {a:?} and {b:?}; expected forms like 1.2.3 or v1.2.3-beta.1"
        ));
    };
    Ok(left.numbers.cmp(&right.numbers).then_with(|| match (&left.prerelease, &right.prerelease) {
        (None, None) => std::cmp::Ordering::Equal,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (Some(_), None) => std::cmp::Ordering::Less,
        (Some(l), Some(r)) => l.cmp(r),
    }))
}

/// A published release that is newer than this build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Release {
    pub version: String,
    pub name: String,
    pub html_url: String,
    /// This channel's Windows installer for this CPU.
    pub download_url: String,
}

/// Reads a `releases/latest` reply. Drafts, prereleases and tags that are
/// not versions are `None`. Only `https://` links are kept.
pub(crate) fn parse_release(value: &serde_json::Value) -> Option<Release> {
    if value["draft"] == true || value["prerelease"] == true {
        return None;
    }
    let tag = value["tag_name"].as_str()?;
    parse_version(tag)?;
    let html_url = value["html_url"].as_str().filter(|url| url.starts_with("https://"))?;
    let arch = if cfg!(target_arch = "aarch64") { ["arm64", "aarch64"] } else { ["x64", "amd64"] };
    // `<brand>-v<version>-windows-<arch>-setup.exe` (scripts/installer.iss).
    // The brand prefix keeps out the other channels' installers and the
    // Electron app's `Ceteris-Setup-<version>-x64.exe`.
    let prefix = format!("{}-v", super::channel::current().package_brand().to_lowercase());
    // A release without that installer is not offered at all: the Electron
    // releases on the same repository (`Ceteris-Setup-*`) and other
    // channels' releases must not raise a notice here.
    let download_url = value["assets"].as_array().and_then(|assets| {
        assets.iter().find_map(|asset| {
            let name = asset["name"].as_str()?.to_lowercase();
            let url = asset["browser_download_url"].as_str()?;
            (url.starts_with("https://")
                && name.starts_with(&prefix)
                && name.ends_with("-setup.exe")
                && arch.iter().any(|token| name.contains(token)))
            .then(|| url.to_owned())
        })
    })?;
    let name = value["name"].as_str().filter(|name| !name.is_empty()).unwrap_or(tag);
    Some(Release {
        version: tag.trim_start_matches('v').to_owned(),
        name: name.to_owned(),
        html_url: html_url.to_owned(),
        download_url,
    })
}

/// The newer release in `value`, or `None` when this build is current.
///
/// # Errors
/// The release tag or this build's version cannot be compared.
pub(crate) fn newer_release(
    value: &serde_json::Value,
    current: &str,
) -> Result<Option<Release>, String> {
    let Some(release) = parse_release(value) else { return Ok(None) };
    Ok((compare_versions(&release.version, current)? == std::cmp::Ordering::Greater)
        .then_some(release))
}

/// Asks GitHub for the latest release. Blocking.
///
/// # Errors
/// Network failure, a non-success status (rate limit, repo moved) or a reply
/// that is not JSON; the message names the URL.
pub(crate) fn check() -> Result<Option<Release>, String> {
    let agent = ureq::config::Config::builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .build()
        .new_agent();
    let mut response = agent
        .get(RELEASES_API)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "Ceteris-update-check")
        .call()
        .map_err(|error| {
            format!("update check {RELEASES_API} failed: {error}; check the network or the proxy")
        })?;
    let status = response.status().as_u16();
    if status == 404 {
        return Ok(None);
    }
    if !(200..300).contains(&status) {
        return Err(format!(
            "update check {RELEASES_API} returned {status}; GitHub may be rate limiting, try \
             again later"
        ));
    }
    let value: serde_json::Value = response
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_json()
        .map_err(|error| format!("update check {RELEASES_API}: reply is not JSON: {error}"))?;
    newer_release(&value, current_version())
}

/// What the settings button dot, the settings rows and About show, shared by
/// every window. One check runs at a time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Status {
    pub checking: bool,
    /// The newest release found. Kept through a later failed check, so a
    /// flaky network does not hide a known update.
    pub release: Option<Release>,
    /// Why the last check failed; cleared by the next good one.
    pub error: Option<String>,
    /// Unix seconds of the last finished check.
    pub checked_at: Option<i64>,
    /// The version the notice was raised for, so it shows once per version.
    announced: Option<String>,
}

impl Status {
    /// Marks a check as running. `false` when one already runs.
    pub(crate) fn begin(&mut self) -> bool {
        !std::mem::replace(&mut self.checking, true)
    }

    /// Records a finished check at `now` and returns the release to announce
    /// in a notice: a newer version than the last one announced.
    pub(crate) fn finish(
        &mut self,
        result: Result<Option<Release>, String>,
        now: i64,
    ) -> Option<Release> {
        self.checking = false;
        self.checked_at = Some(now);
        match result {
            Ok(release) => {
                self.error = None;
                self.release = release;
            },
            Err(error) => self.error = Some(error),
        }
        let release = self.release.as_ref()?;
        if self.announced.as_deref() == Some(release.version.as_str()) {
            return None;
        }
        self.announced = Some(release.version.clone());
        Some(release.clone())
    }
}

/// Debug builds only: `CETERIS_UPDATE_FEED_FILE` names a JSON file that
/// stands in for the GitHub reply, so sandbox runs can show an update
/// without the network.
#[cfg(debug_assertions)]
fn fake_feed() -> Option<Result<Option<Release>, String>> {
    let path = std::env::var_os("CETERIS_UPDATE_FEED_FILE")?;
    let path = std::path::PathBuf::from(path);
    Some(
        std::fs::read_to_string(&path)
            .map_err(|error| format!("update feed file {}: {error}", path.display()))
            .and_then(|text| {
                serde_json::from_str::<serde_json::Value>(&text).map_err(|error| {
                    format!("update feed file {} is not JSON: {error}", path.display())
                })
            })
            .and_then(|value| newer_release(&value, current_version())),
    )
}

/// [`check`], or the fake feed of a debug sandbox run. Blocking.
///
/// # Errors
/// As [`check`].
pub(crate) fn fetch() -> Result<Option<Release>, String> {
    #[cfg(debug_assertions)]
    if let Some(result) = fake_feed() {
        return result;
    }
    check()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cmp::Ordering;

    #[test]
    fn versions_compare_with_prereleases_before_releases() {
        assert_eq!(compare_versions("v0.4.9", "0.4.8"), Ok(Ordering::Greater));
        assert_eq!(compare_versions("1.0", "1.0.0"), Ok(Ordering::Equal));
        assert_eq!(compare_versions("1.0.0-beta.1", "1.0.0"), Ok(Ordering::Less));
        assert_eq!(compare_versions("1.0.0-beta.2", "1.0.0-beta.1"), Ok(Ordering::Greater));
        assert!(compare_versions("latest", "1.0.0").is_err());
        assert!(compare_versions("1.0.0-", "1.0.0").is_err());
    }

    fn release(tag: &str) -> serde_json::Value {
        json!({
            "tag_name": tag, "name": "", "html_url": "https://github.com/x/releases/1",
            "draft": false, "prerelease": false,
            "assets": [
                {"name": "Ceteris-Setup-9.0.0-x64.exe", "browser_download_url": "https://dl/electron.exe"},
                {"name": "CeterisBeta-v9.0.0-windows-x64-setup.exe", "browser_download_url": "https://dl/beta.exe"},
                {"name": "Ceteris-v9.0.0-windows-x64.zip", "browser_download_url": "https://dl/x64.zip"},
                {"name": "Ceteris-v9.0.0-windows-x64-setup.exe", "browser_download_url": "https://dl/x64.exe"},
                {"name": "Ceteris-v9.0.0-windows-arm64-setup.exe", "browser_download_url": "http://dl/arm.exe"},
            ],
        })
    }

    #[test]
    fn newer_release_is_found_with_the_installer_for_this_cpu() {
        let found = newer_release(&release("v9.0.0"), "1.0.0").unwrap().unwrap();
        assert_eq!(found.version, "9.0.0");
        assert_eq!(found.name, "v9.0.0");
        if cfg!(target_arch = "x86_64")
            && super::super::channel::current().package_brand() == "Ceteris"
        {
            // Not the Electron setup, the beta setup or the zip.
            assert_eq!(found.download_url, "https://dl/x64.exe");
        }
        assert_eq!(newer_release(&release("v1.0.0"), "1.0.0"), Ok(None));
    }

    #[test]
    fn drafts_prereleases_and_bad_tags_are_ignored() {
        let mut draft = release("v9.0.0");
        draft["draft"] = json!(true);
        assert_eq!(parse_release(&draft), None);
        let mut pre = release("v9.0.0");
        pre["prerelease"] = json!(true);
        assert_eq!(parse_release(&pre), None);
        assert_eq!(parse_release(&release("nightly")), None);
    }
    fn found(version: &str) -> Release {
        Release {
            version: version.to_owned(),
            name: version.to_owned(),
            html_url: "https://github.com/x/releases/1".to_owned(),
            download_url: "https://dl/x64.exe".to_owned(),
        }
    }

    #[test]
    fn a_found_release_is_announced_once_per_version() {
        let mut status = Status::default();
        assert!(status.begin());
        assert!(!status.begin(), "a second check waits for the first");
        assert_eq!(status.finish(Ok(Some(found("9.0.0"))), 10), Some(found("9.0.0")));
        assert!(!status.checking);
        assert_eq!(status.checked_at, Some(10));
        status.begin();
        assert_eq!(status.finish(Ok(Some(found("9.0.0"))), 20), None);
        assert_eq!(status.release, Some(found("9.0.0")));
        status.begin();
        assert_eq!(status.finish(Ok(Some(found("9.1.0"))), 30), Some(found("9.1.0")));
    }

    #[test]
    fn a_failed_check_keeps_the_known_release_and_a_good_one_clears_the_error() {
        let mut status = Status::default();
        status.begin();
        status.finish(Ok(Some(found("9.0.0"))), 10);
        status.begin();
        assert_eq!(status.finish(Err("offline".to_owned()), 20), None);
        assert_eq!(status.release, Some(found("9.0.0")));
        assert_eq!(status.error.as_deref(), Some("offline"));
        status.begin();
        assert_eq!(status.finish(Ok(None), 30), None);
        assert_eq!((status.release, status.error), (None, None));
    }

    /// A newer release whose only installer is the Electron app's (or
    /// another channel's) is no update for this build.
    #[test]
    fn a_release_without_this_channels_installer_is_skipped() {
        let mut electron = release("v9.0.0");
        electron["assets"] = json!([
            {"name": "Ceteris-Setup-9.0.0-x64.exe", "browser_download_url": "https://dl/electron.exe"},
            {"name": "Ceteris-Setup-9.0.0-arm64.exe", "browser_download_url": "https://dl/electron-arm.exe"},
        ]);
        assert_eq!(newer_release(&electron, "1.0.0"), Ok(None));
        let mut other_channel = release("v9.0.0");
        other_channel["assets"] = json!([
            {"name": "CeterisBeta-v9.0.0-windows-x64-setup.exe", "browser_download_url": "https://dl/b.exe"},
            {"name": "CeterisDev-v9.0.0-windows-x64-setup.exe", "browser_download_url": "https://dl/d.exe"},
        ]);
        if super::super::channel::current().package_brand() == "Ceteris" {
            assert_eq!(newer_release(&other_channel, "1.0.0"), Ok(None));
        }
        let mut none = release("v9.0.0");
        none["assets"] = json!([]);
        assert_eq!(parse_release(&none), None);
    }

    /// The debug feed file stands in for GitHub: an Electron release in it
    /// raises nothing, a GPUI one does. The only test that sets the variable.
    #[cfg(debug_assertions)]
    #[test]
    fn the_fake_feed_skips_electron_releases() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("feed.json");
        let mut electron = release("v9.0.0");
        electron["assets"] = json!([
            {"name": "Ceteris-Setup-9.0.0-x64.exe", "browser_download_url": "https://dl/electron.exe"},
        ]);
        std::fs::write(&path, electron.to_string()).unwrap();
        // SAFETY: no other test reads or writes CETERIS_UPDATE_FEED_FILE.
        unsafe { std::env::set_var("CETERIS_UPDATE_FEED_FILE", &path) };
        assert_eq!(fetch(), Ok(None));
        std::fs::write(&path, release("v9.0.0").to_string()).unwrap();
        let found = fetch();
        unsafe { std::env::remove_var("CETERIS_UPDATE_FEED_FILE") };
        if cfg!(target_arch = "x86_64")
            && super::super::channel::current().package_brand() == "Ceteris"
        {
            assert_eq!(found.unwrap().map(|release| release.version), Some("9.0.0".to_owned()));
        }
    }
}
