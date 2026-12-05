[CmdletBinding()]
param(
    [ValidateSet('debug', 'release')]
    [string] $Configuration = 'release',
    [string] $TargetDirectory,
    # Release channel compiled in (CETERIS_CHANNEL): data folder, app id and
    # names. scripts/channel.ps1 has the package names that go with it.
    [ValidateSet('stable', 'beta', 'dev')]
    [string] $Channel = 'stable',
    # Tests only: the pinned ConPTY runtime is fetched from NuGet otherwise.
    [switch] $SkipRuntime
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if ([string]::IsNullOrWhiteSpace($TargetDirectory)) {
    $TargetDirectory = Join-Path $repo 'target'
} elseif (-not [IO.Path]::IsPathRooted($TargetDirectory)) {
    $TargetDirectory = Join-Path $repo $TargetDirectory
}
# The bundled ConPTY (conpty.dll, OpenConsole.exe) is not in the repository. The
# build script copies it from assets/windows/conhost next to the executable, and
# the zip and installer package it from there, so fetch the pinned, hash checked
# pair first, as Pebrel's release workflow does. The script skips files that
# already match. The path is absolute because the script resolves it with .NET.
if (-not $SkipRuntime) {
    & (Join-Path $PSScriptRoot 'prepare-windows-runtime.ps1') -Destination (Join-Path $repo 'assets\windows\conhost')
}
$previousTargetDirectory = $env:CARGO_TARGET_DIR
$previousChannel = $env:CETERIS_CHANNEL
Push-Location $repo
try {
    $env:CARGO_TARGET_DIR = [IO.Path]::GetFullPath($TargetDirectory)
    $env:CETERIS_CHANNEL = $Channel
    # Keep the feature graph identical for the initial build, ZIP and installer.
    # The acceptance lab is tested by CI but does not supply a packaged binary.
    $arguments = @(
        'build', '--locked', '--timings',
        '-p', 'pebrel', '--bin', 'ceteris', '--bin', 'ceteris-cli',
        '-p', 'pebrel_hook', '--bin', 'ceteris-hook',
        '-p', 'ceteris_mcp', '--bin', 'ceteris-mcp',
        '--features', 'pebrel/gpui-shell'
    )
    if ($Configuration -eq 'release') { $arguments += '--release' }
    & cargo @arguments
    if ($LASTEXITCODE -ne 0) {
        throw "Cargo Windows product build failed with exit code $LASTEXITCODE"
    }
} finally {
    $env:CARGO_TARGET_DIR = $previousTargetDirectory
    $env:CETERIS_CHANNEL = $previousChannel
    Pop-Location
}
