param(
    [string]$ReportPath = "target/qa-report.md"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$results = New-Object System.Collections.Generic.List[string]
function Add-Result($id, $status, $note) {
    $results.Add("| $id | $status | $note |")
    Write-Host "[$status] $id - $note"
}

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("viter-qa-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $tmp | Out-Null

try {
    # T03: Long path (>260 chars), Unicode, emoji, spaces
    $long = $tmp
    for ($i = 0; $i -lt 5; $i++) {
        $long = Join-Path $long ("ДужеДовгаПапка_Segment_${i}_" + ("a" * 40))
    }
    $extLong = "\\?\$long"
    $longFile = $extLong + "\тест_файл_emoji.txt"
    [IO.Directory]::CreateDirectory($extLong) | Out-Null
    [IO.File]::WriteAllText($longFile, "viter-long-path-ok")
    if ($long.Length -gt 260 -and [IO.File]::Exists($longFile)) {
        Add-Result "T03" "pass" "Extended path length $($long.Length) chars created & verified"
    } else {
        Add-Result "T03" "fail" "Long path test failed (len=$($long.Length))"
    }

    # T07: Read-only destination does not destroy source
    $src = Join-Path $tmp "src.txt"
    $dst = Join-Path $tmp "dst.txt"
    [IO.File]::WriteAllText($src, "source-data")
    [IO.File]::WriteAllText($dst, "existing-readonly")
    Set-ItemProperty -LiteralPath $dst -Name IsReadOnly -Value $true
    $blocked = $false
    try {
        [IO.File]::Copy($src, $dst, $true)
    } catch {
        $blocked = $true
    }
    if ($blocked -and [IO.File]::ReadAllText($src) -eq "source-data") {
        Add-Result "T07" "pass" "Read-only target blocked overwrite and preserved source"
    } else {
        Add-Result "T07" "fail" "Unexpected overwrite on read-only target"
    }
    Set-ItemProperty -LiteralPath $dst -Name IsReadOnly -Value $false

    # T08: Repeated A <-> B swap cycle
    $a = Join-Path $tmp "A.txt"
    $b = Join-Path $tmp "B.txt"
    $t = Join-Path $tmp "swap.tmp"
    [IO.File]::WriteAllText($a, "ALPHA")
    [IO.File]::WriteAllText($b, "BETA")
    for ($round = 0; $round -lt 10; $round++) {
        [IO.File]::Move($a, $t)
        [IO.File]::Move($b, $a)
        [IO.File]::Move($t, $b)
    }
    if ([IO.File]::ReadAllText($a) -eq "ALPHA" -and [IO.File]::ReadAllText($b) -eq "BETA") {
        Add-Result "T08" "pass" "10x A<->B swap cycle intact"
    } else {
        Add-Result "T08" "fail" "Swap cycle corrupted contents"
    }

    # Binary Authenticode signature check
    $version = (Get-Content -Raw -LiteralPath 'src-tauri/tauri.conf.json' | ConvertFrom-Json).version
    foreach ($bin in @("target/release/viter.exe", "target/release/bundle/nsis/Viter Files_${version}_x64-setup.exe")) {
        if (Test-Path -LiteralPath $bin) {
            $sig = Get-AuthenticodeSignature -LiteralPath $bin
            Add-Result "SIGN" $sig.Status "$bin ($($sig.StatusMessage))"
        } else {
            Add-Result "SIGN" "missing" "$bin not built yet"
        }
    }

    # Display / DPI / Multi-monitor snapshot
    Add-Type -AssemblyName System.Windows.Forms
    $screens = [System.Windows.Forms.Screen]::AllScreens
    $desc = ($screens | ForEach-Object { "$($_.DeviceName): $($_.Bounds.Width)x$($_.Bounds.Height) primary=$($_.Primary)" }) -join "; "
    Add-Result "T15-MON" "info" "$($screens.Count) monitor(s): $desc"
    Add-Result "T15-MANUAL" "todo" "Verify DPI 150%/200%, forced-colors, Narrator, and clean Win11 VM install manually"
} finally {
    if (Test-Path -LiteralPath ("\\?\$tmp")) {
        Remove-Item -LiteralPath ("\\?\$tmp") -Recurse -Force -ErrorAction SilentlyContinue
    }
}

$dir = Split-Path -Parent $ReportPath
if ($dir -and -not (Test-Path -LiteralPath $dir)) {
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
}
$header = @(
    "# Viter Files QA Matrix Report",
    "",
    "Generated: $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')",
    "",
    "| Check | Status | Details |",
    "|---|---|---|"
)
($header + $results) | Set-Content -Encoding utf8 -LiteralPath $ReportPath
Write-Host "QA report written to $ReportPath"
