# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/PlaneAndConstructionColors.cpp
# check-all sources: app/view/PlaneAndConstructionColors.hpp app/view/ViewController.cpp
# check-all sources: app/view/PreferencesRestore.cpp app/framework/Cursors.cpp app/sketch/SketchOverlay.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli tools/ui-scripts/plane-construction-colors.json
# check-all sources: tools/ui-scripts/plane-construction-colors.mitcad-ui
# check-all sources: tools/ui-scripts/plane-construction-colors-restore.mitcad-ui
# Plane color and Construction curve color (mitcad#4680, mitcad#4770) in
# the build VM, as tools/ui-plane-construction-colors-test.sh on Linux: the
# shared steps on the design mitcad-cli makes
# (tools/ui-scripts/plane-construction-colors.json: a construction plane and
# a sketch with a circle and construction lines from its centre):
#   - the Floating layout on a fresh profile
#     (tools/ui-scripts/plane-construction-colors.mitcad-ui): the default
#     colours at the start; Plane color #505a64 and Construction curve
#     color #20a0a0 chosen through the color dialogs, saved and drawn,
#     outside and in sketch mode;
#   - the Docked layout, MitCad started again on the same settings
#     (tools/ui-scripts/plane-construction-colors-restore.mitcad-ui): both
#     colours drawn at the start of the reopened design; Restore Defaults of
#     Display and then of Sketch give the default colours back, the
#     construction lines' the same as the first run's.
# The pictures of both reported cases are app.ui-windows-plane-construction-colors-look
# (tools/ui-windows-plane-construction-colors-look-test.ps1).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-plane-construction-colors-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-plane-construction-colors'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'plane-construction-colors.mitcad'
$output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/plane-construction-colors.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the design: $($output -join ' / ')" }
$env:MITCAD_TEST_WORK = $work -replace '\\', '/'
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_PREFERENCES_DONE = 'Return' # OK of the Preferences dialog

# Run-Layout name chrome script: the input script in that layout; the
# settings of the test's own stay from one start to the next.
function Run-Layout([string]$Name, [string]$Chrome, [string]$Script) {
  Write-Host "--- the $Chrome layout: $Script"
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Script"
  Ui-StartApp $Name @('--ui=qt', '--no-mcp', "--chrome=$Chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "plane and construction colors driver timed out ($Chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "plane and construction colors driver failed ($Chrome, exit code $exitCode)"
  }
}

# The construction lines' colours the view logged, in order. Only the lines
# that begin with the text: the driver's echo of each step holds it too.
function Construction-Colors {
  $pattern = '^Sketch constrained curves: .*; free construction [0-9.]+ px in (#[0-9a-f]{6}), dashed$'
  foreach ($line in @(Ui-LogLines)) {
    if ($line -match $pattern) { $Matches[1] }
  }
}

Run-Layout 'plane-construction-colors-floating' 'floating' 'plane-construction-colors.mitcad-ui'
Ui-ExpectLog 'Preferences: plane color #505a64' 'floating: Plane color saved'
Ui-ExpectLog 'Preferences: construction curve color #20a0a0' 'floating: Construction curve color saved'
Ui-ExpectLog 'TestDriver: done' 'floating: the planes and the construction lines drawn in the chosen colours'
$defaultConstruction = @(Construction-Colors) | Select-Object -First 1
if (-not $defaultConstruction -or $defaultConstruction -eq '#20a0a0') {
  Ui-Fail "no default construction colour logged (got '$defaultConstruction')"
}
Write-Host "ok   floating: the construction lines in $defaultConstruction by default"

Run-Layout 'plane-construction-colors-docked' 'docked' 'plane-construction-colors-restore.mitcad-ui'
Ui-ExpectLog 'TestDriver: done' 'docked: the choices kept after a restart, Restore Defaults gives the defaults back'
$restored = @(Construction-Colors) | Select-Object -Last 1
if ($restored -ne $defaultConstruction) {
  Ui-Fail "construction lines in $restored after Restore Defaults, not $defaultConstruction"
}
Write-Host "ok   docked: the construction lines in $restored again after Restore Defaults"
Ui-Finish 'UI plane and construction curve colors'
