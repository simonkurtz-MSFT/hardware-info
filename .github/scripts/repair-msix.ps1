param(
    [Parameter(Mandatory)]
    [string] $Version,

    [Parameter(Mandatory)]
    [string] $Confirm,

    [Parameter(Mandatory)]
    [string] $Repository
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$prerelease = node .github\scripts\release.cjs prerelease $Version
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
if ($prerelease -ne 'false') {
    throw 'MSIX repair is allowed only for stable releases.'
}
if ($Confirm -cne "UPLOAD_MSIX_$Version") {
    throw "Set Confirm to UPLOAD_MSIX_$Version to authorize the repair upload."
}

$releaseJson = gh api "repos/$Repository/releases/tags/$Version"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$release = $releaseJson | ConvertFrom-Json
if ($release.draft -or $release.prerelease) {
    throw 'The target release must be published and non-prerelease.'
}
if ($release.tag_name -cne $Version) {
    throw 'The release tag does not match the requested version.'
}
$existingNames = @($release.assets | ForEach-Object { $_.name })
$missingMsixNames = @(
    "hardware-info-$Version-windows-x64.msix",
    "hardware-info-$Version-windows-arm64.msix"
) | Where-Object { $_ -notin $existingNames }
$msixNames = @(
    "hardware-info-$Version-windows-x64.msix",
    "hardware-info-$Version-windows-arm64.msix"
)
if (@($missingMsixNames).Count -ne $msixNames.Count) {
    throw 'MSIX repair refuses to replace an existing Store package.'
}

$remoteTag = git ls-remote origin "refs/tags/$Version" "refs/tags/$Version^{}"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$escapedVersion = [regex]::Escape($Version)
$peeledMatch = [regex]::Match($remoteTag, "(?m)^([0-9a-f]+)\s+refs/tags/$escapedVersion\^\{\}$")
$directMatch = [regex]::Match($remoteTag, "(?m)^([0-9a-f]+)\s+refs/tags/$escapedVersion$")
if ($peeledMatch.Success) {
    $resolvedTagCommit = $peeledMatch.Groups[1].Value
} elseif ($directMatch.Success) {
    $resolvedTagCommit = $directMatch.Groups[1].Value
} else {
    throw 'The target immutable tag was not found.'
}
$headCommit = git rev-parse HEAD
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
if ($resolvedTagCommit -ne $headCommit) {
    throw 'The checked-out revision does not match the target tag.'
}

$repairDirectory = Join-Path $env:RUNNER_TEMP 'msix-repair-input'
New-Item -ItemType Directory -Path $repairDirectory -Force | Out-Null
gh release download $Version --repo $Repository --dir $repairDirectory --pattern '*.zip' --pattern 'SHA256SUMS.txt'
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
node .github\scripts\release.cjs verify $Version $repairDirectory false
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$storeIdentity = @(
    $env:STORE_PACKAGE_NAME,
    $env:STORE_PACKAGE_PUBLISHER,
    $env:STORE_DISPLAY_NAME,
    $env:STORE_PUBLISHER_DISPLAY_NAME
)
$configuredStoreIdentity = @($storeIdentity | Where-Object { -not [string]::IsNullOrWhiteSpace($_) }).Count
if ($configuredStoreIdentity -ne $storeIdentity.Count) {
    throw 'All four Microsoft Store identity variables are required for MSIX repair.'
}

$targetDirectory = (cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json).target_directory
foreach ($arch in @(
    @{ Name = 'x64'; Target = 'x86_64-pc-windows-msvc' },
    @{ Name = 'arm64'; Target = 'aarch64-pc-windows-msvc' }
)) {
    cargo build --release --locked --features microsoft-store --target $arch.Target
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    $storeExe = Join-Path $targetDirectory "$($arch.Target)\release\hardware-info.exe"
    $msix = Join-Path $repairDirectory "hardware-info-$Version-windows-$($arch.Name).msix"
    & .github\scripts\package-msix.ps1 `
        -Executable $storeExe `
        -OutputPath $msix `
        -PackageName $env:STORE_PACKAGE_NAME `
        -Publisher $env:STORE_PACKAGE_PUBLISHER `
        -DisplayName $env:STORE_DISPLAY_NAME `
        -PublisherDisplayName $env:STORE_PUBLISHER_DISPLAY_NAME `
        -Version "$Version.0" `
        -Architecture $arch.Name
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
node .github\scripts\release.cjs checksums $Version $repairDirectory true
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
node .github\scripts\release.cjs verify $Version $repairDirectory true
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$releaseJson = gh api "repos/$Repository/releases/tags/$Version"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$release = $releaseJson | ConvertFrom-Json
$racedNames = @($release.assets | ForEach-Object { $_.name })
foreach ($name in $msixNames) {
    if ($name -in $racedNames) {
        throw 'A Store package appeared while repair was running; do not overwrite it.'
    }
}

gh release upload $Version --repo $Repository `
    (Join-Path $repairDirectory "hardware-info-$Version-windows-x64.msix") `
    (Join-Path $repairDirectory "hardware-info-$Version-windows-arm64.msix")
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
gh release upload $Version --repo $Repository --clobber (Join-Path $repairDirectory 'SHA256SUMS.txt')
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Host "MSIX repair assets uploaded for $Version."
