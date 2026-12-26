# SPDX-License-Identifier: MIT
# check-all sources: app/framework/HangWatchdog.cpp app/framework/HangDumpHelper.cpp app/framework/Dialogs.cpp
# check-all sources: app/framework/TestLoaderLock.cpp app/files/PlaceDialogs.cpp tools/cli
# check-all sources: tools/ui-scripts/hang-dump.mitcad-ui tools/ui-scripts/hang-file-dialog.mitcad-ui
# The hang's dump and line (mitcad#6553, GitHub mitcad/Mitcad#1903) in the
# build VM:
#   1. The UI thread hangs for 15 s holding the loader lock, which MitCad's
#      own MiniDumpWriteDump would wait for: mitcad-cli.exe writes the dump
#      before the hang ends; the file is a minidump of this MitCad with a
#      stack and a state for each of its threads, the UI thread's too.
#   2. Open, Browse... with the system's file dialog, not Qt's: a hang inside
#      it is logged with "in UI step: the system's file dialog". With
#      MITCAD_HANG_DUMP=0: no dump, and no process made for one.
#   3. MitCad killed without a hang: the process kept for a dump goes too.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-hang-dump-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-hang-dump'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
if (-not (Test-Path $Cli)) { Ui-Fail "mitcad-cli.exe is not built: $Cli" }
$env:MITCAD_TEST_LOG_URLS = '1'
$env:MITCAD_TEST_STEP_MS = '100'
# Above a slow step of a software renderer: the first hang is the script's.
$env:MITCAD_HANG_WATCHDOG_MS = '3000'
foreach ($name in 'MITCAD_SESSION_LOG', 'MITCAD_DEBUG_LOG', 'MITCAD_HANG_DUMP', 'MITCAD_TEST_INPUT') {
  Remove-Item "Env:$name" -ErrorAction SilentlyContinue
}

# A log folder of this run and step: an earlier run's files stay out of it.
$run = [Guid]::NewGuid().ToString('N')
function New-Logs([string]$Name) {
  $folder = Join-Path $script:UiOut "logs-$run-$Name"
  New-Item -ItemType Directory -Force $folder | Out-Null
  $env:MITCAD_DEBUG_LOG_DIR = $folder
  return $folder
}

# The script to its end; MitCad runs on (stay).
function Wait-Script([string]$Description) {
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while (-not "$(Ui-LogText)".Contains('TestDriver: done (')) {
    if ($script:UiProcess.HasExited) { Ui-Fail "${Description}: a step failed" }
    if ($clock.ElapsedMilliseconds -gt 120000) { Ui-Fail "${Description}: the driver timed out" }
    Start-Sleep -Milliseconds 100
  }
}

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class SystemDialogs {
    delegate bool EnumProc(IntPtr hwnd, IntPtr lparam);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc proc, IntPtr lparam);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd, StringBuilder text, int max);

    // The process's dialog windows of the system's own class.
    public static int Count(int pid) {
        int count = 0;
        EnumWindows((h, l) => {
            uint owner;
            GetWindowThreadProcessId(h, out owner);
            var cls = new StringBuilder(256);
            GetClassName(h, cls, 256);
            if (owner == (uint)pid && cls.ToString() == "#32770") ++count;
            return true;
        }, IntPtr.Zero);
        return count;
    }
}
'@

# Get-DumpThreads file: the dump's process id and its threads (id, the bytes
# of its stack and of its state), read from the file's own tables; every
# table and stack must lie inside the file.
function Get-DumpThreads([string]$Path) {
  $bytes = [System.IO.File]::ReadAllBytes($Path)
  if ($bytes.Length -lt 32) { Ui-Fail "the dump is $($bytes.Length) bytes" }
  if ([System.Text.Encoding]::ASCII.GetString($bytes, 0, 4) -cne 'MDMP') { Ui-Fail 'the dump does not begin as a minidump' }
  $streams = [BitConverter]::ToUInt32($bytes, 8)
  $directory = [BitConverter]::ToUInt32($bytes, 12)
  $processId = 0
  $threads = @()
  for ($i = 0; $i -lt $streams; $i++) {
    $entry = $directory + 12 * $i
    $type = [BitConverter]::ToUInt32($bytes, $entry)
    $size = [BitConverter]::ToUInt32($bytes, $entry + 4)
    $at = [BitConverter]::ToUInt32($bytes, $entry + 8)
    if ([long]$at + $size -gt $bytes.Length) { Ui-Fail "the dump's table $type is cut" }
    if ($type -eq 15) {
      # MiscInfoStream: its size, its flags (1: the process id is there).
      if ([BitConverter]::ToUInt32($bytes, $at + 4) -band 1) { $processId = [BitConverter]::ToUInt32($bytes, $at + 8) }
    } elseif ($type -eq 3) {
      # ThreadListStream: the count, then 48 bytes a thread.
      $count = [BitConverter]::ToUInt32($bytes, $at)
      for ($t = 0; $t -lt $count; $t++) {
        $thread = $at + 4 + 48 * $t
        $stack = [BitConverter]::ToUInt32($bytes, $thread + 32)
        $stackAt = [BitConverter]::ToUInt32($bytes, $thread + 36)
        $state = [BitConverter]::ToUInt32($bytes, $thread + 40)
        $stateAt = [BitConverter]::ToUInt32($bytes, $thread + 44)
        if ([long]$stackAt + $stack -gt $bytes.Length -or [long]$stateAt + $state -gt $bytes.Length) {
          Ui-Fail "the dump's thread $t is cut"
        }
        $threads += [pscustomobject]@{ Id = [BitConverter]::ToUInt32($bytes, $thread); Stack = $stack; State = $state }
      }
    }
  }
  return [pscustomobject]@{ ProcessId = $processId; Threads = $threads }
}

Write-Host '--- 1. A hang that holds the loader lock: the dump, written meanwhile'
$logs = New-Logs 'lock'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/hang-dump.mitcad-ui'
Ui-StartApp 'lock' @('--ui=qt', '--no-mcp')
$mitcad = $script:UiProcess.Id
Wait-Script 'the hang with the loader lock'
# The process's first thread: the UI thread.
$script:UiProcess.Refresh()
$uiThread = @($script:UiProcess.Threads | Sort-Object StartTime)[0].Id
$log = "$(Ui-LogText)"
$writing = [regex]::Match($log, '(?m)^Hang dump: writing .*\\hang-\d+-\d+\.dmp\r?$')
$by = [regex]::Match($log, '(?m)^Hang dump: mitcad-cli\.exe \(process \d+\) writes it\r?$')
$written = [regex]::Match($log, '(?m)^Hang dump written: (.*\\hang-\d+-\d+\.dmp)\r?$')
$again = [regex]::Match($log, '(?m)^UI responding again after ')
if (-not $writing.Success -or -not $by.Success -or -not $written.Success) { Ui-Fail 'the dump was not written by mitcad-cli.exe' }
if (-not ($writing.Index -lt $by.Index -and $by.Index -lt $written.Index)) { Ui-Fail 'the dump''s lines are out of order' }
if (-not $again.Success -or $written.Index -gt $again.Index) { Ui-Fail 'the dump was written only after the hang had ended' }
Write-Host 'ok   mitcad-cli.exe wrote the dump while the loader lock was held'
$dumps = @(Get-ChildItem -Path $logs -Filter 'hang-*.dmp')
if ($dumps.Count -ne 1 -or $dumps[0].Name -notlike "hang-*-$mitcad.dmp") { Ui-Fail "not this MitCad's one dump: $($dumps.Name -join ', ')" }
$dump = Get-DumpThreads $dumps[0].FullName
if ($dump.ProcessId -ne $mitcad) { Ui-Fail "the dump is of process $($dump.ProcessId), not of MitCad ($mitcad)" }
$empty = @($dump.Threads | Where-Object { $_.Stack -eq 0 -or $_.State -eq 0 })
if ($dump.Threads.Count -lt 2 -or $empty.Count -gt 0) {
  Ui-Fail "$($empty.Count) of the dump's $($dump.Threads.Count) threads have no stack or state"
}
if (-not ($dump.Threads | Where-Object { $_.Id -eq $uiThread })) { Ui-Fail "the UI thread ($uiThread) is not in the dump" }
Write-Host "ok   the dump holds MitCad's $($dump.Threads.Count) threads with their stacks, the UI thread's too"

Write-Host '--- 2. A hang inside the system''s file dialog, with MITCAD_HANG_DUMP=0'
$logs = New-Logs 'dialog'
$env:MITCAD_HANG_DUMP = '0'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/hang-file-dialog.mitcad-ui'
Ui-StartApp 'dialog' @('--ui=qt', '--no-mcp') -NativeDialogs
Wait-Script 'the hang inside the file dialog'
# Qt's own dialog would be a window of Qt's class.
if ([SystemDialogs]::Count($script:UiProcess.Id) -lt 1) { Ui-Fail 'the system''s file dialog is not open' }
if ((Ui-CountLog '(?m)^UI not responding for \d+ s \(last action: [^\r\n]*; in UI step: the system''s file dialog; ') -ne 1) {
  Ui-Fail 'the hang''s line does not name the system''s file dialog'
}
Write-Host 'ok   the hang''s line names the system''s file dialog'
if ((Ui-CountLog '(?m)^Hang dump') -ne 0 -or @(Get-ChildItem -Path $logs -Filter 'hang-*.dmp').Count -ne 0) {
  Ui-Fail 'a dump with MITCAD_HANG_DUMP=0'
}
Ui-StopApp
Write-Host 'ok   no dump and no process for one with MITCAD_HANG_DUMP=0'

Write-Host '--- 3. MitCad killed without a hang'
New-Logs 'killed' | Out-Null
Remove-Item Env:MITCAD_HANG_DUMP, Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
# No hang of a slow start: the process must still wait when MitCad goes.
$env:MITCAD_HANG_WATCHDOG_MS = '60000'
Ui-StartApp 'killed' @('--ui=qt', '--no-mcp')
Ui-ExpectLog 'is ready to write one' 'the process for a dump is made' 30 | Out-Null
$ready = [regex]::Match("$(Ui-LogText)", '(?m)^Hang dump: mitcad-cli\.exe \(process (\d+)\) is ready to write one\r?$')
if (-not $ready.Success) { Ui-Fail 'the log does not name the process for a dump' }
$helper = Get-Process -Id ([int]$ready.Groups[1].Value) -ErrorAction SilentlyContinue
if (-not $helper) { Ui-Fail 'the process for a dump does not wait' }
Ui-StopApp
if (-not $helper.WaitForExit(10000)) { Ui-Fail 'the process for a dump outlives a killed MitCad' }
Write-Host 'ok   the process for a dump ended with MitCad'
Remove-Item Env:MITCAD_HANG_WATCHDOG_MS, Env:MITCAD_DEBUG_LOG_DIR -ErrorAction SilentlyContinue
Write-Host 'PASS: UI Windows hang dump and the hang inside the file dialog'
