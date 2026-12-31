[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string] $Executable,

    [Parameter(Mandatory)]
    [string] $OutputPath,

    [Parameter(Mandatory)]
    [string] $PackageName,

    [Parameter(Mandatory)]
    [string] $Publisher,

    [Parameter(Mandatory)]
    [string] $DisplayName,

    [Parameter(Mandatory)]
    [string] $PublisherDisplayName,

    [Parameter(Mandatory)]
    [string] $Version,

    [Parameter(Mandatory)]
    [ValidateSet('x64', 'arm64')]
    [string] $Architecture
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

if ($PackageName.Length -lt 3 -or $PackageName.Length -gt 50 -or
    $PackageName -notmatch '^[A-Za-z0-9][A-Za-z0-9.-]*[A-Za-z0-9]$') {
    throw 'PackageName must be a 3-50 character Store identity name using letters, digits, periods, and hyphens.'
}
if ($Publisher.Length -gt 2048 -or $Publisher -match '[\x00-\x1f]') {
    throw 'Publisher must be a valid Store publisher identity.'
}
foreach ($value in @($DisplayName, $PublisherDisplayName)) {
    if ([string]::IsNullOrWhiteSpace($value) -or $value.Length -gt 256 -or $value -match '[\x00-\x1f]') {
        throw 'Display names must contain 1-256 printable characters.'
    }
}
if ($Version -notmatch '^(\d{1,5})\.(\d{1,5})\.(\d{1,5})\.(\d{1,5})$' -or
    $Matches[1..4] | Where-Object { [int]$_ -gt 65535 }) {
    throw 'Version must contain four numeric components, each no greater than 65535.'
}
if (-not (Test-Path -LiteralPath $Executable -PathType Leaf)) {
    throw "Packaged executable does not exist: $Executable"
}

$makeAppx = Get-Command MakeAppx.exe -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty Source
if (-not $makeAppx) {
    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $makeAppx = Get-ChildItem -LiteralPath $kits -Filter MakeAppx.exe -Recurse -File -ErrorAction SilentlyContinue |
        Where-Object { $_.Directory.Name -eq 'x64' } |
        Sort-Object FullName -Descending |
        Select-Object -First 1 -ExpandProperty FullName
}
if (-not $makeAppx) {
    throw 'MakeAppx.exe was not found. Install the Windows SDK and retry.'
}

$stage = Join-Path ([System.IO.Path]::GetTempPath()) "hardware-info-msix-$([guid]::NewGuid().ToString('N'))"
try {
    $assets = Join-Path $stage 'Assets'
    New-Item -ItemType Directory -Path $assets -Force | Out-Null
    Copy-Item -LiteralPath $Executable -Destination (Join-Path $stage 'Hardware Info.exe')
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '..\..\LICENSE') -Destination (Join-Path $stage 'license.txt')
    & node (Join-Path $PSScriptRoot 'privacy-text.cjs') `
        (Join-Path $PSScriptRoot '..\..\docs\privacy.md') `
        (Join-Path $stage 'privacy.txt')

    $manifestPath = Join-Path $stage 'AppxManifest.xml'
    $manifest = [System.Xml.XmlDocument]::new()
    $manifest.Load((Join-Path $PSScriptRoot '..\..\packaging\AppxManifest.xml'))
    $ns = [System.Xml.XmlNamespaceManager]::new($manifest.NameTable)
    $ns.AddNamespace('pkg', 'http://schemas.microsoft.com/appx/manifest/foundation/windows10')
    $ns.AddNamespace('uap', 'http://schemas.microsoft.com/appx/manifest/uap/windows10')

    $identity = $manifest.SelectSingleNode('/pkg:Package/pkg:Identity', $ns)
    $identity.SetAttribute('Name', $PackageName)
    $identity.SetAttribute('Version', $Version)
    $identity.SetAttribute('Publisher', $Publisher)
    $identity.SetAttribute('ProcessorArchitecture', $Architecture)
    $manifest.SelectSingleNode('/pkg:Package/pkg:Properties/pkg:DisplayName', $ns).InnerText = $DisplayName
    $manifest.SelectSingleNode('/pkg:Package/pkg:Properties/pkg:PublisherDisplayName', $ns).InnerText = $PublisherDisplayName
    $manifest.SelectSingleNode('/pkg:Package/pkg:Applications/pkg:Application/uap:VisualElements', $ns).SetAttribute('DisplayName', $DisplayName)

    $settings = [System.Xml.XmlWriterSettings]::new()
    $settings.Encoding = [System.Text.UTF8Encoding]::new($false)
    $settings.Indent = $true
    $writer = [System.Xml.XmlWriter]::Create($manifestPath, $settings)
    try {
        $manifest.Save($writer)
    } finally {
        $writer.Dispose()
    }

    Add-Type -AssemblyName System.Drawing
    $storeIconPath = Join-Path $PSScriptRoot '..\..\packaging\Assets\StoreIcon.png'
    if (-not (Test-Path -LiteralPath $storeIconPath -PathType Leaf)) {
        throw "Microsoft Store icon source does not exist: $storeIconPath"
    }
    $source = [System.Drawing.Bitmap]::FromFile([System.IO.Path]::GetFullPath($storeIconPath))
    try {
        if ($source.Width -ne 300 -or $source.Height -ne 300) {
            throw 'Microsoft Store icon source must be exactly 300 by 300 pixels.'
        }
        foreach ($size in @(44, 50, 150)) {
            $bitmap = [System.Drawing.Bitmap]::new(
                $size,
                $size,
                [System.Drawing.Imaging.PixelFormat]::Format32bppArgb
            )
            $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
            try {
                $graphics.Clear([System.Drawing.Color]::Transparent)
                $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
                $graphics.DrawImage($source, 0, 0, $size, $size)
                $name = switch ($size) {
                    44 { 'Square44x44Logo.png' }
                    50 { 'StoreLogo.png' }
                    150 { 'Square150x150Logo.png' }
                }
                $bitmap.Save((Join-Path $assets $name), [System.Drawing.Imaging.ImageFormat]::Png)
            } finally {
                $graphics.Dispose()
                $bitmap.Dispose()
            }
        }
    } finally {
        $source.Dispose()
    }

    $parent = Split-Path -Parent $OutputPath
    if ($parent) {
        New-Item -ItemType Directory -Path $parent -Force | Out-Null
    }
    & $makeAppx pack /d $stage /p $OutputPath /o
    $unpacked = Join-Path $stage 'validation'
    & $makeAppx unpack /p $OutputPath /d $unpacked
    foreach ($path in @(
        'AppxManifest.xml',
        'Hardware Info.exe',
        'license.txt',
        'privacy.txt',
        'Assets\StoreLogo.png',
        'Assets\Square44x44Logo.png',
        'Assets\Square150x150Logo.png'
    )) {
        if (-not (Test-Path -LiteralPath (Join-Path $unpacked $path) -PathType Leaf)) {
            throw "Packaged MSIX is missing $path"
        }
    }
} finally {
    if (Test-Path -LiteralPath $stage) {
        Remove-Item -LiteralPath $stage -Recurse -Force
    }
}
