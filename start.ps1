#!/usr/bin/env pwsh
#requires -Version 7.3
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$source = Join-Path $root 'scripts/dev.rs'
$binary = Join-Path $root 'target/developer-cli/dev.exe'
$helpFile = Join-Path $root 'scripts/dev-help.txt'

function Test-MenuTerminal($invocation) {
    if ($Host.Name -ne 'ConsoleHost' -or [Console]::IsInputRedirected -or [Console]::IsOutputRedirected) { return $false }
    # pwsh -File appends Out-Default, but has no caller statement to redirect output.
    if (-not $invocation.Statement) { return $true }
    if ($invocation.ExpectingInput -or $invocation.PipelineLength -gt 1) { return $false }
    $syntax = [System.Management.Automation.Language.Parser]::ParseInput($invocation.Statement, [ref]$null, [ref]$null)
    return -not $syntax.Find({
        param($node)
        $node -is [System.Management.Automation.Language.FileRedirectionAst] -and $node.FromStream -in @('Output', 'Information', 'All')
    }, $false)
}

function Show-DeveloperMenu {
    $items = @(Import-Csv -LiteralPath (Join-Path $root 'scripts/dev-menu.txt') -Delimiter '|' |
        Where-Object { -not $_.platform -or $IsWindows })
    $page = 'home'
    $heading = 'Home'
    $color = $Host.UI.SupportsVirtualTerminal -and -not $env:NO_COLOR
    $ignoredModifiers = [ConsoleModifiers]::Alt -bor [ConsoleModifiers]::Control
    while ($true) {
        $choices = @{}
        Write-Host ''
        if ($color) {
            Write-Host "Hardware Info Developer CLI`n===========================" -ForegroundColor Cyan
            Write-Host "`n$heading" -ForegroundColor Yellow
        } else {
            Write-Host "Hardware Info Developer CLI`n===========================`n`n$heading"
        }
        Write-Host ''
        foreach ($item in $items) {
            if ($item.page -eq $page) {
                $choices[$item.key] = $item
                Write-Host "   [$($item.key)]  $($item.label)"
            }
        }
        Write-Host ''
        if ($page -ne 'home') { Write-Host '   [b]  Back' }
        Write-Host "   [h]  Help`n   [q]  Quit"
        Write-Host "`nSelect an option: " -NoNewline
        do {
            $pressed = [Console]::ReadKey($true)
            $key = ([string]$pressed.KeyChar).ToLowerInvariant()
        } until (-not ($pressed.Modifiers -band $ignoredModifiers) -and $key -cmatch '^[a-z0-9]$')
        Write-Host $key
        if ($key -eq 'q') { return }
        if ($key -eq 'h') {
            Get-Content -LiteralPath $helpFile | Out-Host
        } elseif ($key -eq 'b' -and $page -ne 'home') {
            $page = 'home'
            $heading = 'Home'
        } elseif (-not $choices.ContainsKey($key)) {
            Write-Host "Unknown choice: $key."
        } elseif ($page -eq 'home') {
            $page = $choices[$key].target
            $heading = $choices[$key].label
        } else {
            $action = $choices[$key].target
            Write-Host "`n>>> .\start.ps1 $action"
            & $PSCommandPath $action
            if ($LASTEXITCODE -ne 0) { [Console]::Error.WriteLine("$action exited with code $LASTEXITCODE.") }
        }
    }
}

$arguments = @($args)
if ($arguments.Count -eq 0 -and (Test-MenuTerminal $MyInvocation)) {
    Show-DeveloperMenu
    exit 0
}
if ($arguments.Count -eq 0 -or ($arguments.Count -eq 1 -and $arguments[0] -in @('help', '--help', '-h'))) {
    Get-Content -LiteralPath $helpFile
    exit 0
}
if ($arguments[0] -eq 'install-build-tools') {
    if ($arguments.Count -ne 1) {
        [Console]::Error.WriteLine('Usage: install-build-tools')
        exit 2
    }
    & (Join-Path $root 'scripts/install-build-tools.ps1')
    exit $LASTEXITCODE
} elseif ($arguments[0] -eq 'setup') {
    if ($arguments.Count -eq 1) { $target = 'native' }
    elseif ($arguments.Count -eq 3 -and $arguments[1] -eq '--target' -and $arguments[2] -cin @('native', 'x64', 'arm64')) {
        $target = $arguments[2]
    } else {
        [Console]::Error.WriteLine('Usage: setup [--target native|x64|arm64]')
        exit 2
    }
    if (-not (Get-Command rustup -CommandType Application -ErrorAction SilentlyContinue)) {
        [Console]::Error.WriteLine('Install Rust with rustup, reopen PowerShell, then rerun setup. See docs/development.md.')
        exit 1
    }
    $channel = (Select-String -LiteralPath (Join-Path $root 'rust-toolchain.toml') -Pattern '^channel = "([^"]+)"$').Matches.Groups[1].Value
    if (-not $channel) { throw 'Cannot read Rust channel from rust-toolchain.toml.' }
    Write-Host "Installing Rust $channel and components via rustup."
    $install = @('toolchain', 'install', $channel, '--no-self-update', '--profile', 'minimal', '--component', 'clippy', '--component', 'rustfmt')
    if ($IsWindows -and $target -ne 'native') {
        $triple = if ($target -eq 'x64') { 'x86_64-pc-windows-msvc' } else { 'aarch64-pc-windows-msvc' }
        $install += @('--target', $triple)
    } elseif ($target -ne 'native') {
        [Console]::Error.WriteLine('Windows MSVC targets require Windows.')
        exit 2
    }
    & rustup @install
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    New-Item -ItemType Directory -Force -Path (Split-Path $binary) | Out-Null
    & rustup run $channel rustc --edition 2024 -D warnings $source -o $binary
    if ($LASTEXITCODE -ne 0) {
        [Console]::Error.WriteLine('If the linker or SDK is missing, run .\start.ps1 install-build-tools. See docs/development.md for MSVC troubleshooting.')
        exit $LASTEXITCODE
    }
    Write-Host "Restoring locked Cargo dependencies for $target."
    $arguments = @('restore', '--target', $target)
} elseif (-not (Test-Path -LiteralPath $binary -PathType Leaf) -or
    (Get-Item -LiteralPath $source).LastWriteTimeUtc -gt (Get-Item -LiteralPath $binary -ErrorAction SilentlyContinue).LastWriteTimeUtc) {
    if ($arguments.Count -eq 1 -and $arguments[0] -eq 'check') {
        foreach ($name in @('rustup', 'rustc', 'cargo')) {
            $tool = Get-Command $name -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
            if ($tool) { Write-Output "$($name): $($tool.Source)" }
            else { [Console]::Error.WriteLine("${name}: not found on PATH") }
        }
    }
    [Console]::Error.WriteLine('Developer CLI is missing or out of date. Run .\start.ps1 setup first.')
    exit 1
}
$payload = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes((ConvertTo-Json -Compress -Depth 3 @{
    executable = $binary
    root = $root
    arguments = $arguments
})))
& pwsh -NoLogo -NoProfile -NonInteractive -File (Join-Path $root 'scripts/dev-process.ps1') -Payload $payload
exit $LASTEXITCODE
