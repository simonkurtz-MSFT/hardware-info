$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$version = $env:RELEASE_VERSION
$signingInput = Join-Path $env:RUNNER_TEMP 'signing-input'
$output = Join-Path $env:RUNNER_TEMP 'release-bundle\release-assets'
New-Item -ItemType Directory -Path $output -Force | Out-Null

foreach ($arch in @(
    @{ Name = 'x64'; Machine = 0x8664 },
    @{ Name = 'arm64'; Machine = 0xaa64 }
)) {
    $build = Join-Path $signingInput $arch.Name
    & .\.github\scripts\verify-signatures.ps1 -ExpectedSubject $env:SIGNING_CERTIFICATE_SUBJECT -Executables @(
        (Join-Path $build 'hardware-info.exe'),
        (Join-Path $build 'hardware-info-cli.exe')
    )
    $stage = Join-Path $env:RUNNER_TEMP "package-$($arch.Name)"
    New-Item -ItemType Directory -Path (Join-Path $stage 'docs') -Force | Out-Null
    Copy-Item (Join-Path $build 'hardware-info.exe'), (Join-Path $build 'hardware-info-cli.exe'), LICENSE, README.md $stage
    Copy-Item docs\privacy.md, docs\sensors.md (Join-Path $stage 'docs')
    $archive = Join-Path $output "hardware-info-$version-windows-$($arch.Name).zip"
    Compress-Archive -Path "$stage\*" -DestinationPath $archive

    $unpacked = Join-Path $env:RUNNER_TEMP "smoke-$($arch.Name)"
    Expand-Archive -Path $archive -DestinationPath $unpacked
    foreach ($file in @('hardware-info.exe', 'hardware-info-cli.exe', 'LICENSE', 'README.md', 'docs\privacy.md', 'docs\sensors.md')) {
        if (-not (Test-Path -LiteralPath (Join-Path $unpacked $file) -PathType Leaf)) {
            throw "Package is missing $file"
        }
    }
    & .\tests\automation\verify-icons.ps1 -Executables @(
        (Join-Path $unpacked 'hardware-info.exe'),
        (Join-Path $unpacked 'hardware-info-cli.exe')
    )
    & .\.github\scripts\verify-signatures.ps1 -ExpectedSubject $env:SIGNING_CERTIFICATE_SUBJECT -Executables @(
        (Join-Path $unpacked 'hardware-info.exe'),
        (Join-Path $unpacked 'hardware-info-cli.exe')
    )
    foreach ($exe in @('hardware-info.exe', 'hardware-info-cli.exe')) {
        if ((Get-FileHash -LiteralPath (Join-Path $build $exe)).Hash -cne
            (Get-FileHash -LiteralPath (Join-Path $unpacked $exe)).Hash) {
            throw "Packaged executable differs from the signed input: $exe"
        }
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
        $description = if ($exe -eq 'hardware-info.exe') { 'Hardware Info' } else { 'Hardware Info CLI' }
        if ($info.FileVersion -cne $version -or $info.ProductVersion -cne $version -or
            $info.ProductName -cne 'Hardware Info' -or $info.FileDescription -cne $description) {
            throw "Executable version metadata does not match the tag: $exe"
        }
    }
    if ($arch.Name -eq 'x64') {
        $help = & (Join-Path $unpacked 'hardware-info-cli.exe') --help
        if (($help -join "`n") -notmatch 'Usage: hardware-info-cli') {
            throw 'Packaged x64 CLI smoke test failed'
        }
    } else {
        Write-Host 'ARM64 package was cross-built and inspected, not executed.'
    }
}
node .github\scripts\release.cjs checksums $version $output
