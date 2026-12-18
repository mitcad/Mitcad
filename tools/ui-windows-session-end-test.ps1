# SPDX-License-Identifier: MIT
# check-all sources: app/framework/SessionEnd.cpp app/framework/SessionEnd.hpp app/platform/SessionEndMessage.hpp
# check-all sources: app/platform/windows/SessionEndMessage.cpp app/files/Autosave.cpp app/files/MainWindowAutosave.cpp
# check-all sources: app/files/LockController.cpp app/files/RemoteController.cpp tools/ui-scripts/session-end-recovery.mitcad-ui
# The end of the user's session asks nothing (mitcad#5442) in the build VM:
# a sign-out (or a remote session's end) sends every top-level window
# WM_QUERYENDSESSION and then WM_ENDSESSION; MitCad hung under its save
# question, left on a screen that was gone. Three runs of the application:
#   1. A modified design (the demo with d3 = 30, autosave every 5 minutes, so
#      nothing is written before): WM_QUERYENDSESSION is answered "may end"
#      and writes the recovery copy; WM_ENDSESSION (wParam TRUE) closes MitCad
#      within a few seconds, without the save question. The copy stays in the
#      recovery folder with the change, its lock gone.
#   2. The next start (tools/ui-scripts/session-end-recovery.mitcad-ui) offers
#      the copy; Restore opens it modified.
#   3. A normal close (WM_CLOSE) of a modified design still asks "Save
#      changes to Untitled?".
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-session-end-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-session-end'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}

# The messages the system sends a window at the session's end.
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class UiSessionEnd {
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint msg, IntPtr wparam,
        IntPtr lparam, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr wparam, IntPtr lparam);
    const uint WM_CLOSE = 0x0010;
    const uint WM_QUERYENDSESSION = 0x0011;
    const uint WM_ENDSESSION = 0x0016;
    const uint SMTO_NORMAL = 0x0000;
    // ENDSESSION_LOGOFF: the user signs out.
    static readonly IntPtr Logoff = new IntPtr(unchecked((int)0x80000000));

    // The window's answer to WM_QUERYENDSESSION (1: the session may end), or
    // -1 when it did not answer in time.
    public static long Query(IntPtr hwnd, uint milliseconds) {
        IntPtr result;
        if (SendMessageTimeout(hwnd, WM_QUERYENDSESSION, IntPtr.Zero, Logoff, SMTO_NORMAL, milliseconds,
                               out result) == IntPtr.Zero) {
            return -1;
        }
        return result.ToInt64();
    }

    // WM_ENDSESSION with wParam TRUE: whether the window handled it in time.
    // Not named End: Windows PowerShell 5.1's binder throws on a static
    // method called End ("the result type ... is not compatible with the
    // result type 'System.Object'"), and the run then hung until ctest's
    // timeout (0.93.0 Windows gate).
    public static bool EndSession(IntPtr hwnd, uint milliseconds) {
        IntPtr result;
        return SendMessageTimeout(hwnd, WM_ENDSESSION, new IntPtr(1), Logoff, SMTO_NORMAL, milliseconds,
                                  out result) != IntPtr.Zero;
    }

    public static void Close(IntPtr hwnd) { PostMessage(hwnd, WM_CLOSE, IntPtr.Zero, IntPtr.Zero); }
}
'@

# Autosave at its default (every 5 minutes): what the folder holds comes
# from the session's end.
Remove-Item Env:MITCAD_TEST_AUTOSAVE_SECONDS -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue

Write-Host '--- 1. A modified design when the session ends'
Ui-StartApp 'session-end' @('--demo', '--set', 'd3=30')
if (Test-Path (Join-Path $script:UiAutosave '*.json')) { Ui-Fail 'a recovery copy was written before the session ended' }
$answer = [UiSessionEnd]::Query($script:UiWindow, 10000)
if ($answer -ne 1) { Ui-Fail "WM_QUERYENDSESSION was answered $answer, not 1 (the session may end)" }
Write-Host 'ok   the session may end'
Ui-ExpectLog 'Session end asked: recovery copies written' 'the question is logged'
Ui-ExpectLog 'Recovery copy of Untitled written: ' 'the recovery copy is written at the question'
$clock = [Diagnostics.Stopwatch]::StartNew()
if (-not [UiSessionEnd]::EndSession($script:UiWindow, 10000)) { Ui-Fail 'WM_ENDSESSION was not handled within 10 s' }
if (-not $script:UiProcess.WaitForExit(5000)) {
  Ui-Fail "MitCad did not exit within 5 s of the session's end: $([UiInput]::Describe($script:UiProcess.Id))"
}
Write-Host "ok   MitCad exited $($clock.ElapsedMilliseconds) ms after the session's end"
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) { Ui-Fail "MitCad exited with code $exitCode" }
$text = Ui-LogText
if ($text -match '(?m)^Save question: ') { Ui-Fail 'the save question was asked at the session''s end' }
Write-Host 'ok   nothing was asked'
if ($text -notmatch 'Session ends \(the system ends it\): recovery copies kept, nothing asked') {
  Ui-Fail 'the session''s end is not logged'
}
if ($text -notmatch 'Session end closes Untitled without asking') { Ui-Fail 'the window did not close as the session ended' }
Write-Host 'ok   the window closed without asking'
$script:UiProcess = $null

$metadata = @(Get-ChildItem -Path $script:UiAutosave -Filter '*.json')
if ($metadata.Count -ne 1) { Ui-Fail "the recovery folder holds $($metadata.Count) metadata files, not 1" }
if (@(Get-ChildItem -Path $script:UiAutosave -Filter '*.lock').Count -ne 0) { Ui-Fail 'the session''s lock was left' }
$about = Get-Content -Raw $metadata[0].FullName | ConvertFrom-Json
if ($about.format -ne 'mitcad-autosave' -or $about.document -ne 'Untitled') {
  Ui-Fail "the recovery copy's metadata is not the autosave's of Untitled: $($about.format) $($about.document)"
}
$copy = Get-Content -Raw (Join-Path $script:UiAutosave $about.project) | ConvertFrom-Json
$d3 = @($copy.parameters | Where-Object { $_.name -eq 'd3' } | ForEach-Object { [double]$_.value })
if ($d3.Count -ne 1 -or [Math]::Abs($d3[0] - 30) -gt 1e-9) { Ui-Fail "the recovery copy has d3 = $($d3 -join ', '), not 30" }
Write-Host 'ok   the recovery copy is kept with the unsaved change, its lock gone'

Write-Host '--- 2. The next start offers the recovery copy'
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/session-end-recovery.mitcad-ui'
Ui-StartApp 'session-end-recovery' @('--ui=qt', '--no-mcp') -Recovery
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the recovery run: the driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the recovery run: the driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: kill' 'the recovery run: the script ran to its end'
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue

Write-Host '--- 3. A normal close still asks'
Ui-StartApp 'session-end-normal-close' @('--demo', '--set', 'd3=30')
Ui-Mark
[UiSessionEnd]::Close($script:UiWindow)
Ui-ExpectNew 'Save question: Untitled' 'closing the window asks whether to save'
Ui-StopApp
Write-Host 'PASS: the end of the session asks nothing; a normal close asks'
