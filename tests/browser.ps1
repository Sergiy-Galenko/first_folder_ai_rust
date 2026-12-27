# Run from the repo with a current release binary. Only uses disposable test data.
param([string]$Exe = 'target\release\viter.exe')
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class ViterWindow {
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int w, int h, uint flags);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr window);
}
'@
$root = Join-Path ([IO.Path]::GetTempPath()) ('viter-browser-' + [Guid]::NewGuid().ToString('N'))
$files = Join-Path $root 'Files'
$first = Join-Path $files 'Album'
[IO.Directory]::CreateDirectory($first) | Out-Null
[IO.File]::WriteAllText((Join-Path $root '.viter-test'), 'Viter Files test v1')
foreach ($n in 1..180) {
    [IO.File]::WriteAllText((Join-Path $files ('Note {0:d3}.txt' -f $n)), "Example $n")
}
foreach ($n in 1..90) {
    $sub = Join-Path $first ('Chapter {0:d2}' -f $n)
    [IO.Directory]::CreateDirectory($sub) | Out-Null
    [IO.File]::WriteAllText((Join-Path $sub 'proof.txt'), "Test $n")
}
Copy-Item -LiteralPath 'ui\icons\viter-files.png' -Destination (Join-Path $files 'Artwork.png')
Copy-Item -LiteralPath 'src-tauri\icons\viter-files.ico' -Destination (Join-Path $files 'Icon.ico')
Copy-Item -LiteralPath $Exe -Destination (Join-Path $files 'Launch.exe')
# File names cover all icon categories. The app never opens these placeholders.
foreach ($name in @('App.py','Backup.zip','Budget.xlsx','Canvas.svg','Demo.pptx','Draft.docx','Example.rs','Footage.mp4','Index.html','Installer.msix','Invoice.pdf','Main.ts','Melody.mp3','Metadata.dat')) {
    [IO.File]::WriteAllText((Join-Path $files $name), '')
}
$listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
$listener.Start()
$port=$listener.LocalEndpoint.Port
$listener.Stop()
$env:VITER_CDP_PORT = [string]$port
$env:VITER_FIXTURE = $root
$env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $root 'WebView2'
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$port --force-renderer-accessibility"
Write-Output "Fixture $root"
$proc=Start-Process -FilePath $Exe -WindowStyle Hidden -PassThru
try {
    for ($retry = 0; $retry -lt 100; $retry++) {
        Start-Sleep -Milliseconds 120
        $proc.Refresh()
        if ($proc.HasExited) {throw 'Unexpected early exit'}
        if ($proc.MainWindowHandle -ne [IntPtr]::Zero -and (Test-Path -LiteralPath "$root\profile\viter.db")) {break}
    }
    if ($proc.MainWindowHandle -eq [IntPtr]::Zero) {throw 'No app window'}
    $hwnd = $proc.MainWindowHandle
    foreach ($screen in ([System.Windows.Forms.Screen]::AllScreens | Sort-Object Primary)) {
        $bounds = $screen.WorkingArea
        $width = [Math]::Min(1320,$bounds.Width - 36)
        $height = [Math]::Min(820,$bounds.Height - 60)
        # SWP_NOZORDER | SWP_NOACTIVATE. Do not alter the system display configuration.
        if (![ViterWindow]::SetWindowPos($hwnd,[IntPtr]::Zero,$bounds.Left+16,$bounds.Top+16,$width,$height,20)) {throw 'Window placement failed'}
        Start-Sleep -Milliseconds 500
        if ([System.Windows.Forms.Screen]::FromHandle($hwnd).DeviceName -ne $screen.DeviceName) {throw 'Wrong screen'}
        $proc.Refresh()
        if (!$proc.Responding) {throw 'Window unresponsive'}
        Write-Output "PASS placement $($screen.DeviceName) DPI $([ViterWindow]::GetDpiForWindow($hwnd))"
    }
    node tests/browser.mjs
    if ($LASTEXITCODE -ne 0) {throw 'Browser checks failed'}
    # Inspect the same UI Automation provider used by Windows screen readers.
    $window = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    $byType = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
        [System.Windows.Automation.ControlType]::ListItem)
    $rows = $window.FindAll([System.Windows.Automation.TreeScope]::Descendants, $byType)
    $names = @($rows | ForEach-Object { $_.Current.Name })
    if (!($names -like 'proof.txt*')) {throw 'Selected file absent from Windows accessibility provider'}
    Write-Output 'PASS Windows UI Automation file name'
} finally {
    if (!$proc.HasExited) {
        if (!$proc.CloseMainWindow() -or !$proc.WaitForExit(12000)) {throw 'Could not close test window'}
    }
    if ($proc.ExitCode -ne 0) {throw "Exit $($proc.ExitCode)"}
}
