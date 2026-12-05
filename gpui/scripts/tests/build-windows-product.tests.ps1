$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$builder = Join-Path $PSScriptRoot '../build-windows-product.ps1'
$originalTarget = $env:CARGO_TARGET_DIR
$originalDirectory = (Get-Location).Path
$global:ProductBuildCalls = @()
$global:ProductBuildChannels = @()
$global:ProductBuildExit = 0
$originalChannel = $env:CETERIS_CHANNEL
function global:cargo {
    $global:ProductBuildCalls += ,@($args)
    $global:ProductBuildChannels += $env:CETERIS_CHANNEL
    $global:LASTEXITCODE = $global:ProductBuildExit
}
try {
    $env:CARGO_TARGET_DIR = 'preserve-caller-target'
    & $builder -Configuration release -TargetDirectory target -SkipRuntime
    if ($global:ProductBuildCalls.Count -ne 1) { throw 'Expected one product build' }
    $arguments = $global:ProductBuildCalls[0]
    $packages = @(); $binaries = @()
    for ($i = 0; $i -lt $arguments.Count - 1; $i++) {
        if ($arguments[$i] -eq '-p') { $packages += $arguments[$i + 1] }
        if ($arguments[$i] -eq '--bin') { $binaries += $arguments[$i + 1] }
    }
    if (($packages -join ',') -ne 'pebrel,pebrel_hook,ceteris_mcp') { throw 'Unexpected package selection' }
    if (($binaries -join ',') -ne 'ceteris,ceteris-cli,ceteris-hook,ceteris-mcp') { throw 'Unexpected product binaries' }
    foreach ($required in @('--locked', '--release', '--features', 'pebrel/gpui-shell')) {
        if ($required -notin $arguments) { throw "Missing product build argument: $required" }
    }
    if ('--workspace' -in $arguments) { throw 'Packaging must not build the acceptance lab' }
    if ($env:CARGO_TARGET_DIR -ne 'preserve-caller-target') { throw 'Caller target changed' }
    if ($global:ProductBuildChannels[0] -ne 'stable') { throw 'The default build must be the stable channel' }
    if ($env:CETERIS_CHANNEL -ne $originalChannel) { throw 'Caller CETERIS_CHANNEL changed' }
    & $builder -Configuration debug -TargetDirectory target -SkipRuntime
    if ('--release' -in $global:ProductBuildCalls[1]) { throw 'Debug build selected release' }
    & $builder -Configuration release -TargetDirectory target -SkipRuntime -Channel beta
    if ($global:ProductBuildChannels[2] -ne 'beta') { throw 'A beta build must compile with CETERIS_CHANNEL=beta' }
    if ($env:CETERIS_CHANNEL -ne $originalChannel) { throw 'Caller CETERIS_CHANNEL changed' }
    $global:ProductBuildExit = 27
    $failed = $false
    try { & $builder -Configuration release -TargetDirectory target -SkipRuntime } catch {
        $failed = $_.Exception.Message -match 'exit code 27'
    }
    if (-not $failed) { throw 'Cargo failure must fail packaging' }
    if ($env:CARGO_TARGET_DIR -ne 'preserve-caller-target') { throw 'Failure changed caller target' }
    if ((Get-Location).Path -ne $originalDirectory) { throw 'Failure changed caller directory' }
    # 本地调试仍允许构建；分发入口必须在执行构建或收集文件之前拒绝调试包。
    foreach ($name in @('package-release.ps1', 'build-installer.ps1')) {
        $packager = Join-Path $PSScriptRoot "../$name"
        $rejected = $false
        try { & $packager -Configuration debug } catch {
            $rejected = $_.FullyQualifiedErrorId -like 'ParameterArgumentValidationError*'
        }
        if (-not $rejected) { throw "$name must reject non-portable debug builds" }
    }
    Write-Output 'build-windows-product.tests.ps1: PASS'
} finally {
    $env:CARGO_TARGET_DIR = $originalTarget
    $env:CETERIS_CHANNEL = $originalChannel
    Remove-Item Function:\cargo
    Remove-Variable ProductBuildCalls,ProductBuildChannels,ProductBuildExit -Scope Global
}
