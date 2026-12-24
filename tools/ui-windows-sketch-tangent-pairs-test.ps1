# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SymbolHover.cpp app/sketch/SketchOverlay.cpp app/framework/TestDriverSketch.cpp
# check-all sources: core/sketch tools/cli
# check-all sources: tools/ui-scripts/sketch-tangent-pairs.mitcad-ui tools/ui-scripts/sketch-tangent-pairs.json
# A Tangent between two curves shows a symbol beside each of them
# (mitcad#5894, GitHub mitcad/Mitcad#1839) on Windows, the shared input
# script tools/ui-scripts/sketch-tangent-pairs.mitcad-ui as
# tools/ui-sketch-tangent-pairs-test.sh runs it on Linux, in the Floating
# and the Docked layout: a slot's end arc tangent to a vertical
# construction line and to a bottom line, in either order, shows a symbol
# of each Tangent and each line its own; each symbol selects and hovers its
# own Tangent; Delete from either side removes that one alone and Undo
# brings it back; a circle with two lines tangent to it shows a symbol of
# each.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sketch-tangent-pairs-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-tangent-pairs'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'tangent-pairs.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-tangent-pairs.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the sketch tangent pairs design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_REVEAL_MS = '1500'
$env:MITCAD_TEST_REVEAL_LINGER_MS = '5000'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sketch-tangent-pairs.mitcad-ui'
foreach ($layout in @('floating', 'docked')) {
  Ui-StartApp "sketch-tangent-pairs-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "sketch tangent pairs driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "sketch tangent pairs driver failed ($layout, exit code $exitCode)"
  }
  foreach ($pair in @(@('k11', 'c4'), @('k11', 'c7'), @('k12', 'c4'), @('k12', 'c10'))) {
    $id = $pair[0]
    $entity = $pair[1]
    $found = Ui-LogLines | Where-Object { $_ -match "^Constraint $id glyph at [0-9]+,[0-9]+ \(tangent by $entity\)$" }
    if (-not $found) { Ui-Fail "${layout}: $id's symbol beside $entity is not logged" }
  }
  Write-Host "ok   ${layout}: the arc shows both Tangents' symbols, each line its own"
  Ui-ExpectLog 'Sketch symbol hover: k12 shows c4 c10 in #' "${layout}: the arc's second Tangent symbol shows its own pair"
  Ui-ExpectLog 'TestDriver: done' "${layout}: four symbols for two Tangents, picked, hovered, deleted and undone"
  Ui-StopApp
}
Write-Host 'PASS: sketch tangent pairs'
