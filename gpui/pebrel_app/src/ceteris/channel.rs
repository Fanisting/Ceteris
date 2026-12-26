//! Release channel of this build. The table lives in
//! `pebrel_settings::channel` so the data directory resolver can use it.

pub(crate) use pebrel_settings::channel::Channel;

/// The channel this binary was built for (`CETERIS_CHANNEL` at build time).
pub(crate) fn current() -> Channel {
    pebrel_settings::channel::CHANNEL
}

#[cfg(test)]
mod tests {
    use pebrel_settings::channel::ALL;

    const INSTALLER: &str = include_str!("../../../scripts/installer.iss");
    const PACKAGE_NAMES: &str = include_str!("../../../scripts/channel.ps1");

    /// The installer's `#if Channel == "<id>"` block.
    fn installer_block(id: &str) -> &'static str {
        let start = INSTALLER
            .find(&format!("Channel == \"{id}\""))
            .unwrap_or_else(|| panic!("installer.iss has no block for channel {id}"));
        let block = &INSTALLER[start..];
        &block[..block.find("\n#e").expect("the channel block ends with #elif or #else")]
    }

    #[test]
    fn installer_and_package_scripts_use_the_channel_table() {
        for channel in ALL {
            let block = installer_block(channel.id());
            for (define, value) in [
                ("ChannelName", channel.display_name()),
                ("ChannelBrand", channel.package_brand()),
                ("ExeName", channel.exe_name()),
                ("CliName", channel.cli_name()),
                ("HookName", format!("{}.exe", channel.hook_helper()).as_str()),
                ("ChannelAppUserModelId", channel.windows_app_id()),
                ("ChannelKey", channel.registry_key()),
            ] {
                let line = format!("#define {define} \"{value}\"");
                assert!(block.contains(&line), "installer.iss {}: missing {line}", channel.id());
            }
            let row = PACKAGE_NAMES
                .lines()
                .find(|line| line.trim_start().starts_with(&format!("{} = @{{", channel.id())))
                .unwrap_or_else(|| panic!("channel.ps1 has no row for {}", channel.id()));
            for (field, value) in [
                ("DisplayName", channel.display_name()),
                ("PackageBrand", channel.package_brand()),
                ("ExeName", channel.exe_name()),
                ("CliName", channel.cli_name()),
                ("HookName", format!("{}.exe", channel.hook_helper()).as_str()),
            ] {
                let pair = format!("{field} = '{value}'");
                assert!(row.contains(&pair), "channel.ps1 {}: missing {pair}", channel.id());
            }
        }
    }
}
