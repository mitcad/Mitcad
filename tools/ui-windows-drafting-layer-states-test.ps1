# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_layers.rs core/model-api/src/drafting_line.rs core/drafting/src/layers.rs
# check-all sources: core/drafting/src/layers core/drafting/src/command/layer_cmds.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-layer-states.mitcad-ui tools/ui-scripts/drafting-layer-states.json
# Layer merge, delete and layer states of 2D drafting (mitcad#5224) in the
# build VM: the steps tools/ui-scripts/drafting-layer-states.mitcad-ui on
# the design that mitcad-cli makes (tools/ui-scripts/drafting-layer-states.json:
# Drawing1 with the layers A, B, Walls and C and a line on each of A, B
# and C): Merge Layers... merges A and B into Walls, Delete Layer deletes the
# used layer C with its line moved to layer 0, a layer state saved on the
# command line gives Walls back on after it was turned off. First
# (mitcad#5311) Walls, whose handle is A while a layer is named A, is
# changed from the layer panel (On, Freeze, Lock, a rename, Make Current,
# Isolate, Color): each command names it by its name and changes Walls.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-layer-states-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-layer-states'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-layer-states.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-layer-states.mitcad-ui'
Ui-StartApp 'drafting-layer-states' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'drafting layer states driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting layer states driver failed (exit code $exitCode)"
}
Ui-ExpectLog '"cmd":"drafting_merge_layers"' 'Merge Layers merged A and B'
Ui-ExpectLog '"cmd":"drafting_all_layers"' 'Unlock All unlocked every layer'
Ui-ExpectLog '"entities":"move"' 'Delete Layer moved the used layer''s entity'
Ui-ExpectLog 'TestDriver: model text layers.name=Walls.on = false' 'Walls turned off'
Ui-ExpectLog 'TestDriver: model text layers.name=Walls.on = true' 'the layer state turned Walls on again'
Ui-ExpectLog 'TestDriver: done' 'layers merged, a used layer deleted, a layer state saved and restored'
Ui-StopApp
Write-Host 'PASS: drafting layer states'
