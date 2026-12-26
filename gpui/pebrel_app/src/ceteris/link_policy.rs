//! Which links Ceteris hands to the system (security-shell, 软件定义书 14.9):
//! links found in terminal output and in the answer reader open in the
//! browser only when they are `http://` or `https://`. Every other scheme
//! (`mailto:`, `vscode://`, `ms-settings:`, `search-ms:`, custom protocol
//! handlers) is refused, because a program printing text must not be able to
//! start arbitrary handlers through one click.
//!
//! Local file paths are not links in this sense: the callers resolve them
//! first (`file_uri::try_open_local_link_with_cwd`) and only ask here about
//! what is left. A user configured hint command (`hints` in the Lua config)
//! is the user's own choice and is not filtered.
//!
//! Pure; the callers show the refusal as a toast.

/// Whether `target` may open in the system browser.
pub(crate) fn opens_in_browser(target: &str) -> bool {
    let target = target.trim();
    let Some((scheme, rest)) = target.split_once("://") else { return false };
    (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        && !rest.is_empty()
        && !rest.starts_with('/')
        && !target.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::opens_in_browser;

    #[test]
    fn only_http_and_https_with_a_host_open() {
        for ok in ["https://example.com", "http://localhost:3000/a?b=c", "HTTPS://Example.com/x"] {
            assert!(opens_in_browser(ok), "{ok}");
        }
        for refused in [
            "mailto:a@b.c",
            "vscode://file/c:/x",
            "ms-settings:privacy",
            "search-ms:query=x",
            "file:///C:/Windows/System32/calc.exe",
            "javascript:alert(1)",
            "ftp://example.com",
            "https://",
            "https:///path",
            "http://example.com/\u{7}bell",
            "example.com",
            "",
        ] {
            assert!(!opens_in_browser(refused), "{refused:?}");
        }
    }
}
