# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/CommandPresenter.hpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/commands/ConstructCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/value-editor-tab.mitcad-ui tools/ui-scripts/value-editor-tab.json
# Tab and Shift+Tab in the 3D View's value editor follow the panel's own
# order (mitcad#5623, mitcad#5662) on Windows, as
# tools/ui-value-editor-tab-test.sh on Linux and
# tools/ui-macos-value-editor-tab-test.sh on macOS: the shared steps
# tools/ui-scripts/value-editor-tab.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/value-editor-tab.json, one construction point).
# Points from Coordinates: X, Tab, Y, Tab, Z typed without a click, each
# value opening the editor at its arrow, Shift+Tab back to Y; a second row
# the same from its X arrow; OK adds both points at the typed coordinates.
# In the Floating and the Docked layout.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-value-editor-tab-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-value-editor-tab'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/value-editor-tab.mitcad-ui'
foreach ($layout in @('floating', 'docked')) {
  # A design of its own for each layout.
  $design = Join-Path $work "value-editor-tab-$layout.mitcad"
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/value-editor-tab.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "the design was not made ($layout)" }
  Ui-StartApp "value-editor-tab-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "value editor Tab driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "value editor Tab driver failed ($layout, exit code $exitCode)"
  }
  Ui-ExpectLog 'Value box Points from Coordinates Tab: points.0.x -> points.0.y (its panel field)' "${layout}: Tab in X's editor gives Y's field the keyboard"
  Ui-ExpectLog 'Value box Points from Coordinates points.0.y opened by typing: 2' "${layout}: Y typed after Tab opens the editor at Y's arrow"
  Ui-ExpectLog 'Value box Points from Coordinates Shift+Tab: points.0.z -> points.0.y (its panel field)' "${layout}: Shift+Tab goes back to Y"
  Ui-ExpectLog 'Value box Points from Coordinates Tab: points.1.y -> points.1.z (its panel field)' "${layout}: the second row the same"
  Ui-ExpectLog 'Points from Coordinates: 2 features added as one undo step' "${layout}: OK adds both points"
  Ui-ExpectLog 'TestDriver: done' "${layout}: the points at the typed coordinates"
}
Ui-StopApp
Write-Host 'PASS: value editor Tab'
