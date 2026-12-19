param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class PickerTest {
    [DllImport("user32.dll", CharSet=CharSet.Unicode)]
    public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll", EntryPoint="GetWindowLongW")]
    public static extern uint GetWindowLong(IntPtr hwnd, int index);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)]
    public static extern bool PostMessage(IntPtr hwnd, uint message, int key, int data);
}
'@

function Wait-Window($class, $title) {
    $deadline = [DateTime]::UtcNow.AddSeconds(30)
    do {
        if ($app.HasExited) { throw "Nibloom exited with code $($app.ExitCode)" }
        $window = [IntPtr]::Zero
        while (($window = [PickerTest]::FindWindowEx([IntPtr]::Zero, $window, $class, $title)) -ne [IntPtr]::Zero) {
            [uint32]$owner = 0
            [void][PickerTest]::GetWindowThreadProcessId($window, [ref]$owner)
            if ($owner -eq $app.Id -and [PickerTest]::IsWindowVisible($window)) { return $window }
        }
        Start-Sleep -Milliseconds 200
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "No visible $class window titled '$title' for Nibloom"
}

# Bind single keys so this check does not depend on the runner's global keyboard focus.
$env:APPDATA = Join-Path $env:RUNNER_TEMP 'picker-test'
New-Item -Force -ItemType Directory "$env:APPDATA/nibloom" | Out-Null
'{"language":"en-US","update":{"autoCheck":false},"keyboard":{"shortcuts":{"openFile":["f6"],"openFolder":["f7"]}}}' | Set-Content "$env:APPDATA/nibloom/config.json"
$app = Start-Process $Exe -ArgumentList '--new-instance','README.md' -PassThru
try {
    $main = Wait-Window 'NshWindow' ([NullString]::Value)
    Start-Sleep -Seconds 3
    $style = [PickerTest]::GetWindowLong($main, -16)
    Write-Host ('Main window style: 0x{0:X8}' -f $style)
    $caption = 0x00C00000
    $popup = 0x80000000L
    if (($style -band $caption) -ne $caption -or ($style -band $popup)) {
        throw 'Native window animations require WS_CAPTION without WS_POPUP'
    }
    foreach ($action in @(@(0x75, 0x40, 'Open'), @(0x76, 0x41, 'Open Folder'))) {
        $key, $scan, $title = $action
        $data = ($scan -shl 16) -bor 1
        [void][PickerTest]::PostMessage($main, 0x100, $key, $data)
        [void][PickerTest]::PostMessage($main, 0x101, $key, $data -bor 0xc0000000)
        $dialog = Wait-Window '#32770' $title
        Write-Host "Opened native $title dialog"
        [void][PickerTest]::PostMessage($dialog, 0x10, 0, 0)
        Start-Sleep -Seconds 1
        if ([PickerTest]::IsWindowVisible($dialog)) { throw "$title did not close" }
    }
} finally {
    if (!$app.HasExited) { $app.Kill() }
}
