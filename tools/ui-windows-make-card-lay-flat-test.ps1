# SPDX-License-Identifier: MIT
# check-all sources: app/print/MakeBodyCard.cpp app/MainWindowMake.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/document/print_bed.rs tools/cli
# The Make card's Lay Flat (mitcad#2910) on Windows, the shared input
# script tools/ui-scripts/make-card-lay-flat.mitcad-ui as
# tools/ui-make-card-lay-flat-test.sh runs it on Linux: the body selected
# on the Make tab shows its card with On the bed Automatic and Lay Flat
# greyed; its top selected, Lay Flat sets the top as the body's print
# orientation; the design saved keeps it with the body (print_bed_face
# F1:top), and undo takes it away.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-make-card-lay-flat'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'make-card-lay-flat.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/make-card-lay-flat.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'Make card fixture creation failed' }

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/make-card-lay-flat.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '100'
Ui-StartApp 'make-card-lay-flat' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'Make card Lay Flat driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "Make card Lay Flat driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' "the Make card's Lay Flat lays the body on the selected face"

# The design saved keeps the top as the body's print bed face.
$saved = Get-Content -Raw $design | ConvertFrom-Json
$face = $saved.bodies[0].print_bed_face
if ($face -ne 'F1:top') { Ui-Fail "the file keeps '$face', not F1:top" }
Write-Host "ok   the file keeps F1:top as the body's print bed face"
Ui-StopApp
Write-Host "PASS: the Make card's Lay Flat"
