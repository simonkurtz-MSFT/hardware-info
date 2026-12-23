#requires -Version 7.3
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$dir = Join-Path ([IO.Path]::GetTempPath()) "hardware dev test $([guid]::NewGuid().ToString('N'))"
$fixture = Join-Path $root 'target/developer-cli/dev-fixture.exe'
$supervisorScript = Join-Path $root 'scripts/dev-process.ps1'
$supervisor = $null
$pids = @()
New-Item -ItemType Directory -Path $dir | Out-Null
try {
    & rustup run 1.91.0 rustc --edition 2024 -D warnings (Join-Path $PSScriptRoot 'fixture.rs') -o $fixture
    if ($LASTEXITCODE -ne 0) { throw 'Fixture compilation failed.' }
    Copy-Item -LiteralPath (Join-Path $root 'start.ps1') -Destination (Join-Path $dir 'start.ps1')
    $inspection = & (Join-Path $dir 'start.ps1') check
    if ($LASTEXITCODE -ne 1 -or ($inspection -join "`n") -notmatch 'rustup:') {
        throw 'A fresh checkout must inspect PATH and explain setup.'
    }
    Push-Location $dir
    try {
        $help = & (Join-Path $root 'start.ps1') help
        if ($LASTEXITCODE -ne 0 -or ($help -join "`n") -notmatch 'Developer CLI') {
            throw 'Help failed outside the checkout.'
        }
        & (Join-Path $root 'start.ps1') invalid-command
        if ($LASTEXITCODE -ne 2) { throw 'Invalid commands must return exit code 2.' }
    } finally { Pop-Location }
    $payload = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes((ConvertTo-Json -Compress @{
        executable = $fixture; root = 'exit'; arguments = @()
    })))
    & pwsh -NoLogo -NoProfile -NonInteractive -File $supervisorScript -Payload $payload
    if ($LASTEXITCODE -ne 23) { throw 'Supervisor did not preserve the child exit code.' }
    $payload = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes((ConvertTo-Json -Compress @{
        executable = $fixture; root = 'tree'; arguments = @($dir)
    })))
    $start = [Diagnostics.ProcessStartInfo]::new('pwsh')
    $start.UseShellExecute = $false
    foreach ($arg in @('-NoLogo', '-NoProfile', '-NonInteractive', '-File', $supervisorScript, '-Payload', $payload)) {
        $start.ArgumentList.Add($arg)
    }
    $supervisor = [Diagnostics.Process]::Start($start)
    $deadline = [DateTime]::UtcNow.AddSeconds(20)
    while (-not ((Test-Path (Join-Path $dir 'child.pid')) -and (Test-Path (Join-Path $dir 'parent.pid')))) {
        if ($supervisor.HasExited -or [DateTime]::UtcNow -gt $deadline) { throw 'Fixture process tree did not start.' }
        Start-Sleep -Milliseconds 50
    }
    $pids = @([int](Get-Content (Join-Path $dir 'parent.pid')), [int](Get-Content (Join-Path $dir 'child.pid')))
    Stop-Process -Id $supervisor.Id -Force
    $supervisor.WaitForExit()
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    while (@($pids | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }).Count -gt 0) {
        if ([DateTime]::UtcNow -gt $deadline) { throw 'Job cancellation left an owned descendant running.' }
        Start-Sleep -Milliseconds 50
    }
    Write-Output 'Windows Developer CLI launcher and owned-process cleanup passed.'
} finally {
    if ($supervisor -and -not $supervisor.HasExited) { Stop-Process -Id $supervisor.Id -Force }
    foreach ($id in $pids) {
        if (Get-Process -Id $id -ErrorAction SilentlyContinue) { Stop-Process -Id $id -Force }
    }
    Remove-Item -LiteralPath $dir -Recurse -Force
}
