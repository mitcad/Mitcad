# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/framework/TestDriver.cpp tools/cli
# check-all sources: core/sketch core/solver core/model-api/src/sketch.rs
# check-all sources: tools/ui-scripts/sketch-point-alignment.mitcad-ui tools/ui-scripts/sketch-point-alignment.json
# Resting the pointer on a sketch point acquires it while the Sketch
# Palette's Snap to point alignment is on, and a drawing tool snaps level
# or plumb with it and to where two acquired points' guides cross
# (mitcad#4282, mitcad#5755) in the build VM, as
# tools/ui-sketch-point-alignment-test.sh on Linux (mitcad#5775): the shared
# steps tools/ui-scripts/sketch-point-alignment.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/sketch-point-alignment.json): a circle's
# centre plumb with a line's end gets Vertical; a rectangle's corner where
# two points' guides cross gets Horizontal and Vertical; with the setting
# off nothing is acquired; a line's midpoint is acquired and a corner held
# plumb with it follows the line; guides shown without snapping, snapping
# without constraints, a third point, a repeat rest and Esc.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sketch-point-alignment-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-point-alignment'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'points.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-point-alignment.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sketch-point-alignment.mitcad-ui'
Ui-StartApp 'sketch-point-alignment' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'sketch point alignment driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "sketch point alignment driver failed (exit code $exitCode)"
}
Ui-ExpectLog ' p3 (alignment)' 'a circle centre plumb with a line end gets Vertical'
Ui-ExpectLog ' p4 (alignment)' 'a rectangle corner level with a point gets Horizontal'
Ui-ExpectLog ' c1:mid (alignment)' 'a rectangle corner plumb with a line midpoint gets Vertical'
Ui-ExpectLog 'Alignment guides shown without snapping: plumb with c1:mid' 'guides shown without snapping'
Ui-ExpectLog 'TestDriver: done' 'points acquired, aligned to and turned off'
Ui-StopApp
Write-Host 'PASS: sketch point alignment'
