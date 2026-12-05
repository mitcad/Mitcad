# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/MainWindow.cpp tools/cli
# A graphics driver reset while a design is open (mitcad#3319) in the build
# VM, as tools/ui-gl-reset-test.sh on Linux: MITCAD_TEST_GL_RESET, set by
# the shared input script (tools/ui-scripts/gl-reset.mitcad-ui) with the
# test driver's set-env, makes the 3D view find its context reset before a
# frame, on the design that mitcad-cli makes (tools/ui-scripts/gl-failure.json).
# The view lets go of OCCT's resources, attaches again and draws the same
# picture, twice; the selection and the undo history stay, the status line
# says it in words, the design saves, the app quits with exit code 0 and
# writes no crash report.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-gl-reset-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-gl-reset'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$design = Join-Path $script:UiOut 'design.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/gl-failure.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_STEP_MS = '100'
$work = Join-Path $script:UiOut 'run'
New-Item -ItemType Directory -Force $work | Out-Null
Copy-Item $design (Join-Path $work 'first.mitcad') -Force
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/gl-reset.mitcad-ui'
Remove-Item Env:MITCAD_TEST_GL_RESET -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_TEST_GL_FAILURE -ErrorAction SilentlyContinue
Ui-StartApp 'gl-reset' @('--ui=qt', '--no-mcp', '--chrome=floating', '--open', (Join-Path $work 'first.mitcad'))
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
if ((Ui-CountLog '(?m); view rebuilt\r?$') -ne 2) {
  Ui-Fail 'the view was not rebuilt exactly once per reset'
}
Write-Host 'ok   reset twice: rebuilt, the same picture, selection and undo kept, saved, quit cleanly'
Ui-StopApp
Write-Host 'PASS: the 3D view is rebuilt after a graphics driver reset'
