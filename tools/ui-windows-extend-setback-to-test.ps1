# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/features/extend_surface.rs geometry/src/surface_offsets.cpp tools/cli
# check-all sources: tools/ui-scripts/extend-setback-to.json tools/ui-scripts/extend-setback-to.mitcad-ui
# check-all sources: tools/ui-scripts/extend-setback-to-check.json tools/ui-scripts/extend-setback-to-reopen.mitcad-ui
# check-all sources: tools/ui-scripts/extend-setback-to-reopen-check.json
# Extend's negative Distance and its Extent To Object (mitcad#3735) in the
# build VM, as tools/ui-extend-setback-to-test.sh on Linux: the shared steps
# tools/ui-scripts/extend-setback-to.mitcad-ui and
# extend-setback-to-reopen.mitcad-ui on the design that mitcad-cli makes
# (tools/ui-scripts/extend-setback-to.json): a setback of a surface's edge,
# To Object up to a sketch curve and, edited, up to a face, the target
# moved, an invalid target refused in words, saved and opened again; each
# saved design checked by mitcad-cli.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-extend-setback-to-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-extend-setback-to'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'extend-setback-to.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/extend-setback-to.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$phases = @(
  @{ Script = 'extend-setback-to'; Check = 'extend-setback-to-check' },
  @{ Script = 'extend-setback-to-reopen'; Check = 'extend-setback-to-reopen-check' })
foreach ($phase in $phases) {
  $name = $phase.Script
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$name.mitcad-ui"
  Ui-StartApp $name @('--ui=qt', '--no-mcp', '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "${name}: driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${name}: driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${name}: the shared steps"
  if ($name -eq 'extend-setback-to') {
    Ui-ExpectLog 'Added Extend as F7' 'a negative Distance sets the top edge back'
    Ui-ExpectLog 'Added Extend as F8' 'To Object runs the bottom edge up to a sketch curve'
    Ui-ExpectLog 'Edited F8' 'edited, it runs up to the face of the block'
    Ui-ExpectLog 'does not meet the continuation of the surface' 'a target beside the continuation is refused in words'
  }
  Ui-StopApp
  & $Cli run (Join-Path $PSScriptRoot "ui-scripts/$($phase.Check).json") --open $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "${name}: the saved design does not pass $($phase.Check).json" }
}
Write-Host 'PASS: Extend sets an edge back and runs up to objects, kept with the design'
