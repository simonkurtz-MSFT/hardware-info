$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$targetDirectory = (cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json).target_directory
$signingInput = Join-Path $env:RUNNER_TEMP 'signing-input'
if (Test-Path -LiteralPath $signingInput) {
    throw 'Signing input already exists; use a clean runner.'
}

foreach ($arch in @(
    @{ Name = 'x64'; Target = 'x86_64-pc-windows-msvc' },
    @{ Name = 'arm64'; Target = 'aarch64-pc-windows-msvc' }
)) {
    cargo build --release --locked --target $arch.Target
    $build = Join-Path $targetDirectory "$($arch.Target)\release"
    $destination = Join-Path $signingInput $arch.Name
    New-Item -ItemType Directory -Path $destination | Out-Null
    Copy-Item (Join-Path $build 'hardware-info.exe'), (Join-Path $build 'hardware-info-cli.exe') $destination
}
