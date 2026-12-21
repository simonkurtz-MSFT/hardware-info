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
    New-Item -ItemType Directory -Path (Join-Path $stage 'docs') -Force | Out-Null
    Copy-Item (Join-Path $build 'hardware-info.exe') (Join-Path $stage 'Hardware Info.exe')
    Copy-Item (Join-Path $build 'hardware-info-cli.exe') (Join-Path $stage 'Hardware Info CLI.exe')
    Copy-Item LICENSE, README.md $stage
    Copy-Item docs\privacy.md, docs\sensors.md (Join-Path $stage 'docs')
    $archive = Join-Path $output "hardware-info-$version-windows-$($arch.Name).zip"
    Compress-Archive -Path "$stage\*" -DestinationPath $archive

    $unpacked = Join-Path $env:RUNNER_TEMP "smoke-$($arch.Name)"
    Expand-Archive -Path $archive -DestinationPath $unpacked
    foreach ($file in @('Hardware Info.exe', 'Hardware Info CLI.exe', 'LICENSE', 'README.md', 'docs\privacy.md', 'docs\sensors.md')) {
        if (-not (Test-Path -LiteralPath (Join-Path $unpacked $file) -PathType Leaf)) {
            throw "Package is missing $file"
        }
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
}
node .github\scripts\release.cjs checksums $version $output
