param(
    [Parameter(Mandatory = $true)]
    [string[]]$Files,
    [string]$PfxPath = $env:WINDOWS_CERT_PFX_PATH,
    [string]$PfxPassword = $env:WINDOWS_CERT_PASSWORD,
    [string]$Thumbprint = $env:WINDOWS_CERT_THUMBPRINT,
    [string]$TimestampUrl = "http://timestamp.digicert.com",
    [string]$Description = "Viter Files"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function Find-SignTool {
    $cmd = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $kits = Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin"
    if (Test-Path -LiteralPath $kits) {
        $found = Get-ChildItem -LiteralPath $kits -Recurse -Filter signtool.exe -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match '\\x64\\signtool\.exe$' } |
            Sort-Object FullName -Descending |
            Select-Object -First 1
        if ($found) { return $found.FullName }
    }
    throw "signtool.exe not found. Install Windows SDK Signing Tools."
}

$signtool = Find-SignTool
foreach ($file in $Files) {
    if (-not (Test-Path -LiteralPath $file)) {
        throw "File not found: $file"
    }
    $args = @("sign", "/fd", "SHA256", "/tr", $TimestampUrl, "/td", "SHA256", "/d", $Description)
    if ($PfxPath) {
        if (-not (Test-Path -LiteralPath $PfxPath)) {
            throw "Certificate PFX not found: $PfxPath"
        }
        $args += @("/f", $PfxPath)
        if ($PfxPassword) {
            $args += @("/p", $PfxPassword)
        }
    } elseif ($Thumbprint) {
        $args += @("/sha1", $Thumbprint)
    } else {
        throw "Provide -PfxPath (or WINDOWS_CERT_PFX_PATH) or -Thumbprint (or WINDOWS_CERT_THUMBPRINT)."
    }
    $args += $file
    & $signtool @args
    if ($LASTEXITCODE -ne 0) {
        throw "signtool failed for $file (exit code $LASTEXITCODE)"
    }
    $sig = Get-AuthenticodeSignature -LiteralPath $file
    if ($sig.Status -ne "Valid") {
        throw "Signature verification failed for $file: $($sig.Status) - $($sig.StatusMessage)"
    }
    Write-Host "Signed & verified: $file ($($sig.SignerCertificate.Subject))"
}
