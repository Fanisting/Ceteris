/// Per release channel: "Ceteris Next", "Ceteris Next Beta" or "Ceteris Next (dev)".
pub const NAME: &str = pebrel_settings::channel::CHANNEL.display_name();
/// Distinct from the Electron build (`com.fanisting.ceteris`) so toasts,
/// taskbar pins and the Start menu entry never mix the two apps.
pub const WINDOWS_APP_ID: &str = pebrel_settings::channel::CHANNEL.windows_app_id();
pub const LINUX_APP_ID: &str = "io.github.kuddev.pebrel";
pub const LINUX_PREVIEW_APP_ID: &str = "io.github.kuddev.pebrel.preview";
pub const DESCRIPTION: &str = "Ceteris: a terminal for AI coding agents";

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    #[test]
    fn display_name_and_cli_use_ceteris() {
        let mut command = crate::cli::Options::command();
        assert_eq!(command.get_name(), super::NAME);
        assert_eq!(command.get_bin_name(), Some("ceteris"));
        assert!(command.render_version().starts_with(super::NAME));
        assert!(command.render_long_help().to_string().contains(super::DESCRIPTION));
        assert_eq!(crate::config::window::Identity::default().title, super::NAME);
        assert_eq!(crate::config::window::DEFAULT_CLASS, "Ceteris");
    }

    #[test]
    fn linux_desktop_files_match_native_window_identity() {
        for (id, entry) in [
            (
                super::LINUX_APP_ID,
                include_str!("../../packaging/linux/io.github.kuddev.pebrel.desktop"),
            ),
            (
                super::LINUX_PREVIEW_APP_ID,
                include_str!("../../packaging/linux/io.github.kuddev.pebrel.preview.desktop"),
            ),
        ] {
            assert!(entry.lines().any(|line| line == format!("StartupWMClass={id}")));
            assert!(entry.lines().any(|line| line == format!("Icon={id}")));
        }
    }
}
