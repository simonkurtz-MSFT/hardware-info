#requires -Version 7.3
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$dir = Join-Path $root "target/developer-cli/hardware dev test $([guid]::NewGuid().ToString('N'))"
$launcher = Join-Path $root 'start.ps1'
$fixture = Join-Path $root 'target/developer-cli/dev-fixture.exe'
$supervisorScript = Join-Path $root 'scripts/dev-process.ps1'
$supervisor = $null
$pids = @()
New-Item -ItemType Directory -Path $dir | Out-Null
try {
    & rustup run 1.91.0 rustc --edition 2024 -D warnings (Join-Path $PSScriptRoot 'fixture.rs') -o $fixture
    if ($LASTEXITCODE -ne 0) { throw 'Fixture compilation failed.' }
    Copy-Item -LiteralPath $launcher -Destination (Join-Path $dir 'start.ps1')
    $fresh = Join-Path $dir 'start.ps1'
    $scripts = New-Item -ItemType Directory -Path (Join-Path $dir 'scripts')
    Copy-Item -LiteralPath (Join-Path $root 'scripts/install-build-tools.ps1'), (Join-Path $root 'scripts/build-tools.vsconfig') -Destination $scripts.FullName

    # Positive and negative tests: only the fixture is eligible to act as an installer.
    $savedPath = $env:PATH
    $savedProgramFiles = ${env:ProgramFiles(x86)}
    $savedConfig = $env:DEV_TEST_VSCONFIG
    $savedReady = $env:DEV_TEST_VS_READY
    try {
        ${env:ProgramFiles(x86)} = Join-Path $dir 'Program Files (x86)'
        $env:DEV_TEST_VSCONFIG = Join-Path $scripts.FullName 'build-tools.vsconfig'
        $env:DEV_TEST_VS_READY = $null
        $stub = Join-Path $dir 'winget.exe'
        Copy-Item -LiteralPath $fixture -Destination $stub
        $env:PATH = "$dir;$savedPath"
        if ((Get-Command winget.exe -CommandType Application | Select-Object -First 1).Source -ne $stub) {
            throw 'The package manager fixture must take precedence over the host tool.'
        }
        & $fresh install-build-tools --offline
        if ($LASTEXITCODE -ne 2) { throw 'Invalid installer arguments must fail before invoking WinGet.' }
        & $fresh install-build-tools
        if ($LASTEXITCODE -ne 23) { throw 'WinGet must receive the exact build-tools recipe and its exit code must propagate.' }
        $installer = New-Item -ItemType Directory -Path (Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer') -Force
        Copy-Item -LiteralPath $fixture -Destination (Join-Path $installer.FullName 'vswhere.exe')
        & $fresh install-build-tools
        if ($LASTEXITCODE -ne 1) { throw 'An existing incomplete installation must be directed to Import configuration.' }
        $env:DEV_TEST_VS_READY = '1'
        $ready = & $fresh install-build-tools
        if ($LASTEXITCODE -ne 0 -or ($ready -join "`n") -notmatch 'already installed') {
            throw 'An existing complete installation must not run a package manager.'
        }
    } finally {
        $env:PATH = $savedPath
        ${env:ProgramFiles(x86)} = $savedProgramFiles
        $env:DEV_TEST_VSCONFIG = $savedConfig
        $env:DEV_TEST_VS_READY = $savedReady
    }

    $inspection = & $fresh check
    if ($LASTEXITCODE -ne 1 -or ($inspection -join "`n") -notmatch 'rustup:') {
        throw 'A fresh checkout must inspect PATH and explain setup.'
    }
    Push-Location $dir
    try {
        $help = & $launcher help
        if ($LASTEXITCODE -ne 0 -or ($help -join "`n") -notmatch 'Developer CLI') {
            throw 'Help failed outside the checkout.'
        }
        $piped = & $launcher | ForEach-Object { $_ }
        if ($LASTEXITCODE -ne 0 -or ($piped -join "`n") -cne ($help -join "`n")) {
            throw 'The no-argument entrypoint must print help in a pipeline, not prompt.'
        }
        & $launcher > help.out
        if ($LASTEXITCODE -ne 0 -or ((Get-Content -LiteralPath help.out) -join "`n") -cne ($help -join "`n")) {
            throw 'The no-argument entrypoint must print help to a redirected file, not prompt.'
        }
        & $launcher invalid-command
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
# The expected fixture failure leaves $LASTEXITCODE nonzero even when all assertions pass.
exit 0
