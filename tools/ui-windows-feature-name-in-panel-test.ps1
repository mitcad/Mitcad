# SPDX-License-Identifier: MIT
# check-all sources: app/framework/FeatureName.hpp app/framework/FeatureNameField.cpp app/framework/FeatureNameField.hpp
# check-all sources: app/framework/CommandSessionName.cpp app/framework/CommandSession.cpp app/framework/CommandPanelHeader.cpp
# check-all sources: app/MainWindowSketchName.cpp app/MainWindowSketchCancel.cpp app/sketch/SketchPalette.cpp tools/cli
# check-all sources: tools/ui-scripts/feature-name-in-panel.mitcad-ui tools/ui-scripts/feature-name-in-panel.json
# A feature named in its command's panel and a sketch in the Sketch Palette
# (mitcad#6699, GitHub mitcad/Mitcad#1925) on Windows: the shared steps
# tools/ui-scripts/feature-name-in-panel.mitcad-ui, in the Floating and the
# Docked layout, as tools/ui-feature-name-in-panel-test.sh on Linux and
# tools/ui-macos-feature-name-in-panel-test.sh on macOS.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-feature-name-in-panel-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-feature-name-in-panel'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/feature-name-in-panel.mitcad-ui'
foreach ($layout in @('floating', 'docked')) {
  # A design of its own for each layout.
  $design = Join-Path $work "names-$layout.mitcad"
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/feature-name-in-panel.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "the design was not made ($layout)" }
  Ui-StartApp "feature-name-in-panel-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "feature name driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "feature name driver failed ($layout, exit code $exitCode)"
  }
  Ui-ExpectLog 'Extrude: named Main block in its panel' "${layout}: an Extrude named as it is made"
  Ui-ExpectLog 'Sketch named Base lines in its palette' "${layout}: a new sketch named in the Sketch Palette"
  Ui-ExpectLog 'Sketch named Guide lines in its palette' "${layout}: a sketch renamed as it is edited"
  Ui-ExpectLog 'TestDriver: done' "${layout}: every name on the timeline, one undo step each, Cancel keeps them"
}
Ui-StopApp
Write-Host 'PASS: feature name in its panel'
