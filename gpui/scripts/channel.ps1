# Per channel package names (release-channels): stable, beta and dev install and run side by
# side, so each has its own exe, console launcher, installer and zip name.
#
# The app's table is pebrel_settings/src/channel.rs (CETERIS_CHANNEL picks it at build time);
# scripts/installer.iss repeats the installer half. The Rust test in
# pebrel_app/src/ceteris/channel.rs checks that all three agree, so change them together.
#
# Dot source this file, then call Get-CeterisChannel.

function Get-CeterisChannel {
    param(
        [ValidateSet('stable', 'beta', 'dev')]
        [string] $Channel = 'stable'
    )
    $table = @{
        stable = @{ DisplayName = 'Ceteris Next'; PackageBrand = 'Ceteris'; ExeName = 'ceteris.exe'; CliName = 'ceteris.com'; HookName = 'ceteris-hook.exe' }
        beta = @{ DisplayName = 'Ceteris Next Beta'; PackageBrand = 'CeterisBeta'; ExeName = 'ceteris-beta.exe'; CliName = 'ceteris-beta.com'; HookName = 'ceteris-beta-hook.exe' }
        dev = @{ DisplayName = 'Ceteris Next (dev)'; PackageBrand = 'CeterisDev'; ExeName = 'ceteris-dev.exe'; CliName = 'ceteris-dev.com'; HookName = 'ceteris-dev-hook.exe' }
    }
    $names = $table[$Channel]
    [PSCustomObject]@{
        Channel = $Channel
        DisplayName = $names.DisplayName
        PackageBrand = $names.PackageBrand
        ExeName = $names.ExeName
        CliName = $names.CliName
        HookName = $names.HookName
    }
}

# Throws unless `--version` of the built exe names this channel: cargo always writes
# ceteris.exe, so a build of another channel would otherwise be packaged under this
# channel's names. clap prints "<display name> <version>".
function Assert-CeterisChannelBuild {
    param([string] $VersionText, $Names, [string] $Exe)
    $pattern = '^\s*' + [regex]::Escape($Names.DisplayName) + ' [0-9]'
    if ($VersionText -notmatch $pattern) {
        throw "$Exe reports `"$($VersionText.Trim())`" but the $($Names.Channel) channel needs `"$($Names.DisplayName) <version>`". Rebuild with -Channel $($Names.Channel) (CETERIS_CHANNEL=$($Names.Channel))."
    }
}
