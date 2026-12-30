# SPDX-License-Identifier: MIT
# Crash reports in the build VM: with MITCAD_TEST_CRASH=app and model-worker
# the report's stack starts at the crashing function, named from the PDB file
# (mitcad#76); with MITCAD_TEST_CRASH=app-exception the report's message names
# the exception's type and message (mitcad#773); a crash inside the geometry
# kernel is the feature's error and not MitCad's end (mitcad#1422).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-crash-reports-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-crash-reports'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-shots-lib.ps1')

# A crash (mitcad#76), of the window's thread and of the model's worker
# thread (where OCCT's handlers are, the C runtime's signal): the report's
# stack is walked from the fault, so it starts at the crashing function and
# not in the handlers, and names it from the PDB file next to the build's
# executable.
foreach ($where in @('app', 'model-worker')) {
  $crashes = Join-Path $Out "crashes-$where"
  Remove-Item -Recurse -Force $crashes -ErrorAction SilentlyContinue
  $log = Invoke-Mitcad "crash-$where" @('--no-recovery', '--demo') @{
    'MITCAD_TEST_CRASH' = $where; 'MITCAD_CRASH_DIR' = $crashes } -Crash
  Expect-Log $log "MITCAD_TEST_CRASH=$where\)" "${where}: crashed for the test"
  $report = Get-ChildItem -Path $crashes -Filter 'crash-*.crash' -ErrorAction SilentlyContinue | Select-Object -First 1
  if (-not $report) { Fail "${where}: no crash report written"; continue }
  $lines = Get-Content $report.FullName
  $stack = $lines[([Array]::IndexOf($lines, 'stack:') + 1)..([Array]::IndexOf($lines, 'actions:') - 1)]
  $stack | Select-Object -First 4 | ForEach-Object { Write-Host "     $_" }
  if ($lines -notcontains 'signal: EXCEPTION_ACCESS_VIOLATION') { Fail "${where}: the report is not of an access violation" }
  elseif ($stack.Count -lt 3) { Fail "${where}: the report's stack has $($stack.Count) frames" }
  elseif ($stack[0] -match '\\mitcad\.exe!mitcad::crash::crashNow\+0x[0-9a-f]+$') {
    Pass "${where}: the report's stack starts at the crashing function, named"
  } else { Fail "${where}: the report's stack starts at $($stack[0]), not at mitcad::crash::crashNow" }
}

# An exception out of a slot that nothing catches (mitcad#773): the
# unhandled exception filter reads the thrown object before anything
# unwinds, so the report names its type and message.
$crashes = Join-Path $Out 'crashes-app-exception'
Remove-Item -Recurse -Force $crashes -ErrorAction SilentlyContinue
$log = Invoke-Mitcad 'crash-app-exception' @('--no-recovery', '--demo') @{
  'MITCAD_TEST_CRASH' = 'app-exception'; 'MITCAD_CRASH_DIR' = $crashes } -Crash
Expect-Log $log 'MITCAD_TEST_CRASH=app-exception\)' 'app-exception: thrown out of a slot for the test'
$report = Get-ChildItem -Path $crashes -Filter 'crash-*.crash' -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $report) {
  Fail 'app-exception: no crash report written'
} else {
  $lines = Get-Content $report.FullName
  $message = $lines | Where-Object { $_.StartsWith('message: ') } | Select-Object -First 1
  if ($message -match 'std::range_error: thrown for a test \(MITCAD_TEST_CRASH=app-exception\)$') {
    Pass "app-exception: the report names the exception ($message)"
  } else { Fail "app-exception: the report's message is '$message', not the exception's type and message" }
}

# A crash inside the geometry kernel (mitcad#1422): the kernel's handlers
# take it before the application's crash handler ends the process, so the
# fillet fails with it and the application goes on.
$crashes = Join-Path $Out 'crashes-kernel'
$settings = Join-Path $Out 'settings-kernel'
Remove-Item -Recurse -Force $crashes, $settings -ErrorAction SilentlyContinue
$log = Invoke-Mitcad 'kernel-crash' @('--ui=qt', '--no-mcp', '--no-recovery', '--open', (Join-Path $PSScriptRoot 'cli\tests\v1_boss.mitcad')) @{
  'MITCAD_TEST_OCCT_CRASH' = 'fillet'; 'MITCAD_CRASH_DIR' = $crashes
  'MITCAD_SETTINGS_DIR' = $settings
  'MITCAD_TEST_INPUT' = (Join-Path $PSScriptRoot 'ui-scripts\kernel-crash.mitcad-ui') }
Expect-Log $log 'TestDriver: done' 'kernel: the crashing fillet is an error, the application goes on'

Finish-Shots 'UI Windows crash reports test'
