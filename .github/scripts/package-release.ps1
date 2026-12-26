$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class ReleaseIconInspection {
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    public static extern uint ExtractIconExW(string file, int index, IntPtr large, IntPtr small, uint count);
}
'@

$version = $env:RELEASE_VERSION
$storeIdentity = @(
    $env:STORE_PACKAGE_NAME,
    $env:STORE_PACKAGE_PUBLISHER,
    $env:STORE_DISPLAY_NAME,
    $env:STORE_PUBLISHER_DISPLAY_NAME
)
$configuredStoreIdentity = @($storeIdentity | Where-Object { -not [string]::IsNullOrWhiteSpace($_) }).Count
if ($configuredStoreIdentity -ne 0 -and $configuredStoreIdentity -ne $storeIdentity.Count) {
    throw 'Configure all four Microsoft Store identity variables or leave all four empty.'
}
if ($env:STORE_LATEST_STABLE -notin @('true', 'false')) {
    throw 'STORE_LATEST_STABLE must be true or false.'
}
$prerelease = node .github\scripts\release.cjs prerelease $version
if ($env:STORE_LATEST_STABLE -eq 'true' -and $prerelease -eq 'true') {
    throw 'Prereleases cannot produce Microsoft Store packages.'
}
$includeStorePackages = $configuredStoreIdentity -eq $storeIdentity.Count -and $env:STORE_LATEST_STABLE -eq 'true'
$storePackages = $includeStorePackages.ToString().ToLowerInvariant()
$targetDirectory = (cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json).target_directory
$output = Join-Path $env:RUNNER_TEMP 'release-bundle\release-assets'
New-Item -ItemType Directory -Path $output -Force | Out-Null

foreach ($arch in @(
    @{ Name = 'x64'; Target = 'x86_64-pc-windows-msvc'; Machine = 0x8664 },
    @{ Name = 'arm64'; Target = 'aarch64-pc-windows-msvc'; Machine = 0xaa64 }
)) {
    cargo build --release --locked --target $arch.Target
    $build = Join-Path $targetDirectory "$($arch.Target)\release"
    $stage = Join-Path $env:RUNNER_TEMP "package-$($arch.Name)"
    if (Test-Path -LiteralPath $stage) { throw "Package staging directory already exists: $stage" }
    New-Item -ItemType Directory -Path $stage | Out-Null
    Copy-Item (Join-Path $build 'hardware-info.exe') (Join-Path $stage 'Hardware Info.exe')
    Copy-Item (Join-Path $build 'hardware-info-cli.exe') (Join-Path $stage 'Hardware Info CLI.exe')
    Copy-Item LICENSE, README.md $stage
    Copy-Item LICENSE (Join-Path $stage 'license.txt')
    node .github\scripts\privacy-text.cjs docs\privacy.md (Join-Path $stage 'privacy.txt')
    $archive = Join-Path $output "hardware-info-$version-windows-$($arch.Name).zip"
    Compress-Archive -Path "$stage\*" -DestinationPath $archive

    $unpacked = Join-Path $env:RUNNER_TEMP "smoke-$($arch.Name)"
    Expand-Archive -Path $archive -DestinationPath $unpacked
    foreach ($file in @('Hardware Info.exe', 'Hardware Info CLI.exe', 'LICENSE', 'README.md', 'license.txt', 'privacy.txt')) {
        if (-not (Test-Path -LiteralPath (Join-Path $unpacked $file) -PathType Leaf)) {
            throw "Package is missing $file"
        }
    }
    if (Test-Path -LiteralPath (Join-Path $unpacked 'docs')) {
        throw 'Package must not contain a docs directory'
    }
    if (@(Get-ChildItem -LiteralPath $unpacked -Force).Count -ne 6) {
        throw 'Package contains unexpected files or directories'
    }
    foreach ($exe in @('Hardware Info.exe', 'Hardware Info CLI.exe')) {
        $stream = [System.IO.File]::OpenRead((Join-Path $unpacked $exe))
        try {
            $reader = [System.IO.BinaryReader]::new($stream)
            if ($reader.ReadUInt16() -ne 0x5a4d) { throw "Invalid DOS header: $exe" }
            $stream.Position = 0x3c
            $offset = $reader.ReadUInt32()
            $stream.Position = $offset
            if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne $arch.Machine) {
                throw "Incorrect executable architecture: $exe"
            }
        } finally {
            $stream.Dispose()
        }
        $info = (Get-Item (Join-Path $unpacked $exe)).VersionInfo
        $description = if ($exe -eq 'Hardware Info.exe') { 'Hardware Info' } else { 'Hardware Info CLI' }
        $originalFilename = if ($exe -eq 'Hardware Info.exe') { 'hardware-info.exe' } else { 'Hardware Info CLI.exe' }
        if ($info.FileVersion -cne $version -or $info.ProductVersion -cne $version -or
            $info.ProductName -cne 'Hardware Info' -or $info.FileDescription -cne $description -or
            $info.OriginalFilename -cne $originalFilename) {
            throw "Executable version metadata does not match the tag: $exe"
        }
    }
    foreach ($exe in @('Hardware Info.exe', 'Hardware Info CLI.exe')) {
        if ([ReleaseIconInspection]::ExtractIconExW((Join-Path $unpacked $exe), -1, [IntPtr]::Zero, [IntPtr]::Zero, 0) -ne 1) {
            throw "Packaged executable is missing its icon resource: $exe"
        }
    }
    if ($arch.Name -eq 'x64') {
        $help = & (Join-Path $unpacked 'Hardware Info CLI.exe') --help
        if (($help -join "`n") -notmatch 'Usage: hardware-info-cli') {
            throw 'Packaged x64 CLI smoke test failed'
        }
    } else {
        Write-Host 'ARM64 package was cross-built and inspected, not executed.'
    }

    if ($includeStorePackages) {
        cargo build --release --locked --features microsoft-store --target $arch.Target
        $storeExe = Join-Path $targetDirectory "$($arch.Target)\release\hardware-info.exe"
        $msix = Join-Path $output "hardware-info-$version-windows-$($arch.Name).msix"
        & .github\scripts\package-msix.ps1 `
            -Executable $storeExe `
            -OutputPath $msix `
            -PackageName $env:STORE_PACKAGE_NAME `
            -Publisher $env:STORE_PACKAGE_PUBLISHER `
            -DisplayName $env:STORE_DISPLAY_NAME `
            -PublisherDisplayName $env:STORE_PUBLISHER_DISPLAY_NAME `
            -Version "$version.0" `
            -Architecture $arch.Name
    } elseif ($env:STORE_LATEST_STABLE -ne 'true') {
        Write-Host 'Microsoft Store packages require the highest stable SemVer tag merged into main; this release contains ZIP assets only.'
    } else {
        Write-Host 'Microsoft Store identity is not configured; this release contains ZIP assets only.'
    }
}
node .github\scripts\release.cjs checksums $version $output $storePackages
if ($env:GITHUB_OUTPUT) {
    "store_packages=$storePackages" | Add-Content -LiteralPath $env:GITHUB_OUTPUT -Encoding utf8
}
