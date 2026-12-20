$ErrorActionPreference = 'Stop'
$executable = (Resolve-Path 'target\release\hardware-info.exe').Path
$verify = '.\.github\scripts\verify-signatures.ps1'

function Expect-Failure([scriptblock] $Action, [string] $Message) {
    try {
        & $Action
    } catch {
        if ($_.Exception.Message -notlike "*$Message*") { throw }
        return
    }
    throw "Expected failure containing: $Message"
}

Expect-Failure { & $verify -Executables $executable -ExpectedSubject 'CN=Expected' } 'Missing or invalid'
Expect-Failure { & $verify -Executables $executable -ExpectedSubject ' ' } 'expected signing certificate subject'

function Get-AuthenticodeSignature {
    param([string] $LiteralPath)
    return $mockSignature
}

$mockSignature = [pscustomobject]@{
    Status = 'Valid'
    SignatureType = 'Authenticode'
    SignerCertificate = [pscustomobject]@{ Subject = 'CN=Other' }
    TimeStamperCertificate = [pscustomobject]@{}
}
Expect-Failure { & $verify -Executables $executable -ExpectedSubject 'CN=Expected' } 'Unexpected signing certificate subject'
$mockSignature.SignerCertificate.Subject = 'CN=Expected'
$mockSignature.TimeStamperCertificate = $null
Expect-Failure { & $verify -Executables $executable -ExpectedSubject 'CN=Expected' } 'Missing or invalid'
$mockSignature.TimeStamperCertificate = [pscustomobject]@{}
$mockSignature.Status = 'HashMismatch'
Expect-Failure { & $verify -Executables $executable -ExpectedSubject 'CN=Expected' } 'Missing or invalid'
Remove-Item Function:\Get-AuthenticodeSignature

$originalTemp = $env:RUNNER_TEMP
$originalVersion = $env:RELEASE_VERSION
$originalSubject = $env:SIGNING_CERTIFICATE_SUBJECT
$temp = Join-Path ([System.IO.Path]::GetTempPath()) "hardware-info-signing-test-$([guid]::NewGuid())"
try {
    $env:RUNNER_TEMP = $temp
    $env:RELEASE_VERSION = '1.2.3'
    $env:SIGNING_CERTIFICATE_SUBJECT = 'CN=Expected'
    $inputDirectory = Join-Path $temp 'signing-input\x64'
    New-Item -ItemType Directory -Path $inputDirectory -Force | Out-Null
    $signedFixture = (Get-Command pwsh).Source
    $fixtureSubject = (Microsoft.PowerShell.Security\Get-AuthenticodeSignature -LiteralPath $signedFixture).SignerCertificate.Subject
    & $verify -Executables $signedFixture -ExpectedSubject $fixtureSubject
    $tamperedFixture = Join-Path $temp 'tampered.exe'
    Copy-Item $signedFixture $tamperedFixture
    $stream = [System.IO.File]::Open($tamperedFixture, 'Open', 'ReadWrite')
    try {
        $stream.Position = 4096
        $byte = $stream.ReadByte()
        if ($byte -lt 0) { throw 'Signed fixture is too short.' }
        $stream.Position = 4096
        $stream.WriteByte([byte]($byte -bxor 1))
    } finally {
        $stream.Dispose()
    }
    Expect-Failure { & $verify -Executables $tamperedFixture -ExpectedSubject $fixtureSubject } 'Missing or invalid'
    Copy-Item $executable (Join-Path $inputDirectory 'hardware-info.exe')
    Copy-Item 'target\release\hardware-info-cli.exe' (Join-Path $inputDirectory 'hardware-info-cli.exe')
    Expect-Failure { & .\.github\scripts\package-release.ps1 } 'Missing or invalid'
    $output = Join-Path $temp 'release-bundle\release-assets'
    if (@(Get-ChildItem -LiteralPath $output -File).Count -ne 0) {
        throw 'Unsigned input produced release assets.'
    }
} finally {
    $env:RUNNER_TEMP = $originalTemp
    $env:RELEASE_VERSION = $originalVersion
    $env:SIGNING_CERTIFICATE_SUBJECT = $originalSubject
    if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp -Recurse -Force }
}
