param(
    [Parameter(Mandatory)]
    [string[]] $Executables,
    [Parameter(Mandatory)]
    [string] $ExpectedSubject
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if ([string]::IsNullOrWhiteSpace($ExpectedSubject)) {
    throw 'The expected signing certificate subject is required.'
}
$sdkBin = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
$signTool = Get-ChildItem -Path "$sdkBin\*\x64\signtool.exe" -File |
    Sort-Object FullName -Descending | Select-Object -First 1
if ($null -eq $signTool) { throw 'Windows SDK SignTool was not found.' }

foreach ($exe in $Executables) {
    $path = (Resolve-Path -LiteralPath $exe).Path
    $signature = Get-AuthenticodeSignature -LiteralPath $path
    if ($signature.Status -ne 'Valid' -or $signature.SignatureType -ne 'Authenticode' -or
        $null -eq $signature.SignerCertificate -or $null -eq $signature.TimeStamperCertificate) {
        throw "Missing or invalid embedded timestamped Authenticode signature: $exe"
    }
    if ($signature.SignerCertificate.Subject -cne $ExpectedSubject) {
        throw "Unexpected signing certificate subject: $exe"
    }
    & $signTool.FullName verify /pa /all /tw $path
    if ($LASTEXITCODE -ne 0) { throw "SignTool signature verification failed: $exe" }
}
