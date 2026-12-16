# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SymmetryCheck.cpp app/commands/InspectCommands.cpp app/MainWindowPrintAnalysis.cpp
# check-all sources: app/view/PrintOverlay.cpp tools/ui-scripts/symmetry-check.mitcad-ui
# Symmetry Check (mitcad#3867) in the build VM, as
# tools/ui-symmetry-check-test.sh on Linux: the shared steps
# tools/ui-scripts/symmetry-check.mitcad-ui on the 20 mm box centred on the
# origin mitcad-cli makes in the work folder
# (tools/ui-scripts/symmetry-check.json). Inspect > Symmetry Check waits for
# the plane; the origin's YZ plane makes every face symmetric and the body
# symmetric within 0.01 mm; OK keeps it as Symmetry1, which is hidden, shown,
# edited, saved (checked in the file here), deleted and undone.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-symmetry-check-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-symmetry-check'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'symmetry-box.mitcad'
$output = & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/symmetry-check.json') --save $design 2>&1
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the centred box was not made: $($output -join ' / ')" }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/symmetry-check.mitcad-ui'
Ui-StartApp 'symmetry-check' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'symmetry check driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "symmetry check driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Inspect Symmetry Check: asks: Select the plane of symmetry' 'waits for the plane'
Ui-ExpectLog 'Body1 symmetric 6 face(s) 2400.0 mm^2 (100.0 %), asymmetric 0 face(s) 0.0 mm^2 (0.0 %), unique 0 face(s) 0.0 mm^2 (0.0 %), symmetric within 0.01 mm' 'every face symmetric within 0.01 mm'
Ui-ExpectLog 'Kept Symmetry Check as Symmetry1' 'kept in the document'
Ui-ExpectLog 'Deleted analysis Symmetry1' 'deleted from its context menu'
Ui-ExpectLog 'TestDriver: done' 'Symmetry Check through the UI'
$saved = Get-Content -Raw $design
if (-not $saved.Contains('"type": "symmetry"') -or -not $saved.Contains('"name": "Symmetry1"')) {
  Ui-Fail 'no Symmetry1 symmetry analysis in the saved file'
}
Write-Host 'ok   the analysis is in the saved file'
Ui-StopApp
Write-Host 'PASS: Symmetry Check is computed, kept, saved and deleted'
