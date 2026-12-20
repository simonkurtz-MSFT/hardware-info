param(
    [Parameter(Mandatory)]
    [string[]] $Executables
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

foreach ($exe in $Executables) {
    $icon = [System.Drawing.Icon]::ExtractAssociatedIcon((Resolve-Path -LiteralPath $exe).Path)
    if ($null -eq $icon) { throw "No executable icon: $exe" }
    try {
        $bitmap = $icon.ToBitmap()
        try {
            $size = $bitmap.Width
            if ($size -lt 16 -or $bitmap.Height -ne $size -or
                $bitmap.GetPixel(0, 0).A -ne 0 -or
                $bitmap.GetPixel([int]($size * 0.15), [int]($size * 0.85)).ToArgb() -ne
                    [System.Drawing.Color]::FromArgb(255, 15, 108, 189).ToArgb() -or
                $bitmap.GetPixel([int]($size * 0.4), [int]($size * 0.3)).ToArgb() -ne
                    [System.Drawing.Color]::White.ToArgb()) {
                throw "Incorrect executable icon: $exe"
            }
        } finally {
            $bitmap.Dispose()
        }
    } finally {
        $icon.Dispose()
    }
}
