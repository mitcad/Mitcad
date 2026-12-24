# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/Snapshot.cpp app/MainWindow.cpp tools/cli
# check-all sources: app/files/MainWindowAutosave.cpp app/framework/HangWatchdog.cpp
# A graphics driver reset the 3D view cannot recover from (mitcad#5587) in
# the build VM, as tools/ui-gl-reset-lost-test.sh on Linux:
# MITCAD_TEST_GL_RESET=lost-<n>, set by the shared input script
# (tools/ui-scripts/gl-reset-lost.mitcad-ui) with the test driver's set-env,
# makes the view's next frame find a reset whose OCCT context cannot be made
# current, on the design that mitcad-cli makes
# (tools/ui-scripts/gl-failure.json). The recovery copy is written at once,
# the save-and-restart message comes once, the view is hidden and never
# touches its context again, MitCad answers (the hang watchdog at 15 s logs
# no hang), Save and Save As write the design, and the app quits with exit
# code 0 without a crash report.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-gl-reset-lost-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-gl-reset-lost'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$design = Join-Path $script:UiOut 'design.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/gl-failure.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_STEP_MS = '100'
$work = Join-Path $script:UiOut 'run'
# Empty at the start, as the Linux test's folder of its own is: a
# saved-as.mitcad left by an earlier run in the same build folder made Save
# As ask whether to replace it, and nothing was saved.
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
# The recovery folder the library gives to the app (mitcad#6347).
$script:UiAutosave = Join-Path $work 'autosave'
New-Item -ItemType Directory -Force $script:UiAutosave | Out-Null
Copy-Item $design (Join-Path $work 'first.mitcad') -Force
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/gl-reset-lost.mitcad-ui'
# The hang watchdog on, above a slow step of a software renderer: a hang
# after the reset is logged.
$env:MITCAD_HANG_WATCHDOG_MS = '15000'
$env:MITCAD_HANG_DUMP = '0'
Remove-Item Env:MITCAD_TEST_GL_RESET -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_TEST_GL_FAILURE -ErrorAction SilentlyContinue
Ui-StartApp 'gl-reset-lost' @('--ui=qt', '--no-mcp', '--chrome=floating', '--open', (Join-Path $work 'first.mitcad'))
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ((Ui-CountLog '(?m)^TestDriver: FAIL') -gt 0) { Ui-Fail 'a step failed' }
if ((Ui-CountLog '(?m)^TestDriver: quit') -eq 0) { Ui-Fail 'the script did not reach its quit' }
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the app did not quit cleanly (exit code $exitCode)"
}
$crashes = Join-Path $script:UiOut 'crashes'
if ((Test-Path $crashes) -and @(Get-ChildItem -Path $crashes -Filter '*.crash' -File).Count -gt 0) {
  Ui-Fail 'a crash report was written'
}
# The watchdog's own lines only: the script's expect-never step, echoed in
# the log, names the words too.
if ((Ui-CountLog '(?m)^UI not responding') -ne 0) { Ui-Fail 'the hang watchdog logged a hang' }
if ((Ui-CountLog "(?m)^3D view: letting go of OCCT's resources of the lost device: ") -ne 1) {
  Ui-Fail "OCCT's context was not tried exactly once"
}
if ((Ui-CountLog '(?m)^3D view: no graphics: ') -ne 1) { Ui-Fail 'the failure was not logged exactly once' }
if ((Ui-CountLog '(?m)^Status error: The 3D view lost its connection to the graphics card') -ne 1) {
  Ui-Fail 'the message was not shown exactly once'
}
if ((Ui-CountLog '(?m)^3D view: graphics reset detected ') -ne 1) { Ui-Fail 'the reset was not found exactly once' }
Write-Host 'ok   unrecoverable reset: recovery copy, the message once, no retry, no hang, saved, quit cleanly'
Ui-StopApp
Write-Host 'PASS: MitCad answers after a graphics reset the 3D view cannot recover from'
