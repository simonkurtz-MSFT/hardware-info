#requires -Version 7.3
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$PSNativeCommandArgumentPassing = 'Standard'
if (-not $IsWindows) {
    [Console]::Error.WriteLine('Use bash start.sh install-build-tools on Linux.')
    exit 2
}

$config = Join-Path $PSScriptRoot 'build-tools.vsconfig'
$components = (Get-Content -Raw -LiteralPath $config | ConvertFrom-Json).components |
    Where-Object { $_ -like 'Microsoft.VisualStudio.Component.*' }
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
if (Test-Path -LiteralPath $vswhere -PathType Leaf) {
    $probe = @('-products', '*', '-version', '[17.0,)', '-latest', '-property', 'installationPath')
    $installed = & $vswhere @probe
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    if ($installed) {
        $ready = & $vswhere @probe -requires @components
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        if ($ready) {
            Write-Output 'MSVC x64 and ARM64 build tools and the Windows SDK are already installed.'
            exit 0
        }
        [Console]::Error.WriteLine("Visual Studio is already installed. In Visual Studio Installer, choose More > Import configuration for your installation, select `"$config`", then apply the changes.")
        exit 1
    }
}

$winget = Get-Command winget.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $winget) {
    [Console]::Error.WriteLine("WinGet is unavailable. Use Visual Studio Installer with `"$config`" or see docs/development.md#development-prerequisites.")
    exit 1
}
# The override is one installer argument to WinGet; quote the config path for the installer.
$override = "--wait --passive --norestart --config `"$config`""
Write-Host 'Installing Microsoft Visual Studio Build Tools, MSVC x64 and ARM64, and the Windows SDK. Administrator approval may be required.'
& $winget.Source install --id Microsoft.VisualStudio.BuildTools --exact --source winget --override $override
$status = $LASTEXITCODE
if ($status -eq 0) {
    Write-Output 'Open a new PowerShell window and run .\start.ps1 setup. Restart Windows first if the installer requests it.'
} else {
    [Console]::Error.WriteLine("Build tools installation did not complete (WinGet exit code $status). Follow the installer output or see docs/development.md#development-prerequisites.")
}
exit $status
