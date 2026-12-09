# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/browser core/model/src/document/acknowledged_warnings.rs tools/cli
# Acknowledge Warning in the Sketch Palette (mitcad#3956) in the build VM,
# as tools/ui-sketch-acknowledge-warning-test.sh on Linux: the shared steps
# tools/ui-scripts/sketch-acknowledge-warning.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/project-again-successor.json): in Edit
# Sketch the palette acknowledges Sketch3's warning and shows it again,
# Undo, Redo and Cancel Sketch take the sketch edit's way, and the warnings
# badge and the Timeline follow.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sketch-acknowledge-warning-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-acknowledge-warning'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'warned.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/project-again-successor.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sketch-acknowledge-warning.mitcad-ui'
Ui-StartApp 'sketch-acknowledge-warning' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'sketch acknowledge driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "sketch acknowledge driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Acknowledged warning of Sketch3 from the Sketch Palette' 'Acknowledge Warning in the palette'
Ui-ExpectLog 'Showing warning again of Sketch3 from the Sketch Palette' 'Show Warning Again in the palette'
Ui-ExpectLog 'TestDriver: done' 'the palette, the badge and the Timeline follow one state'
Ui-StopApp
Write-Host 'PASS: Sketch Palette Acknowledge Warning'
