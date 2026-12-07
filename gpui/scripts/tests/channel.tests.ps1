# Per channel package names (scripts/channel.ps1) and the guard that a build of one channel
# is never packaged under another channel's names. No build or network needed.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot '../channel.ps1')

$all = @('stable', 'beta', 'dev') | ForEach-Object { Get-CeterisChannel -Channel $_ }
foreach ($field in @('DisplayName', 'PackageBrand', 'ExeName', 'CliName', 'HookName')) {
    $values = @($all | ForEach-Object { $_.$field })
    if (@($values | Sort-Object -Unique).Count -ne 3) { throw "Channels share a $field`: $($values -join ', ')" }
}
$stable = Get-CeterisChannel
if ($stable.Channel -ne 'stable' -or $stable.ExeName -ne 'ceteris.exe' -or $stable.CliName -ne 'ceteris.com') {
    throw 'The default channel must be stable with ceteris.exe and ceteris.com'
}
$beta = Get-CeterisChannel -Channel beta
Assert-CeterisChannelBuild -VersionText "Ceteris Next Beta 0.5.0 (abc1234)`n" -Names $beta -Exe 'x'
Assert-CeterisChannelBuild -VersionText 'Ceteris Next 0.5.0' -Names $stable -Exe 'x'
Assert-CeterisChannelBuild -VersionText 'Ceteris Next (dev) 0.5.0' -Names (Get-CeterisChannel -Channel dev) -Exe 'x'
foreach ($case in @(@{ Text = 'Ceteris Next Beta 0.5.0'; Names = $stable }, @{ Text = 'Ceteris Next 0.5.0'; Names = $beta })) {
    $rejected = $false
    try { Assert-CeterisChannelBuild -VersionText $case.Text -Names $case.Names -Exe 'x' } catch {
        $rejected = $_.Exception.Message -match 'Rebuild with -Channel'
    }
    if (-not $rejected) { throw "A `"$($case.Text)`" build must not pass as $($case.Names.Channel)" }
}
$rejected = $false
try { Get-CeterisChannel -Channel nightly } catch { $rejected = $true }
if (-not $rejected) { throw 'Unknown channels must be rejected' }
Write-Output 'channel.tests.ps1: PASS'
