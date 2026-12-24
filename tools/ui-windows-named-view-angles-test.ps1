# SPDX-License-Identifier: MIT
# check-all sources: app/view/EditNamedView.cpp app/view/ViewAngles.hpp app/browser/BrowserController.cpp
# check-all sources: app/render/RenderImagePanel.cpp app/drawings/DrawingWorkspace.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/named-view-angles.mitcad-ui tools/ui-scripts/named-view-angles-reopen.mitcad-ui
# check-all sources: tools/ui-scripts/named-view-angles-uses.mitcad-ui tools/ui-scripts/named-view-angles.json
# check-all sources: tools/ui-scripts/named-view-angles-uses.json
# Edit Named View... (mitcad#5476, mitcad#5507) in the build VM, as
# tools/ui-named-view-angles-test.sh on Linux: the shared steps on the
# designs mitcad-cli makes in the work folder.
#   - tools/ui-scripts/named-view-angles.mitcad-ui on a block with the named
#     view Detail from the front (tools/ui-scripts/named-view-angles.json):
#     the Browser menu's Edit Named View..., Pitch 20 and Yaw -30 previewed
#     and kept in one undo step, Show View, the angles read back, Cancel,
#     Undo, the angles again and saved; the file keeps the view (read here).
#   - tools/ui-scripts/named-view-angles-reopen.mitcad-ui: the design opened
#     again reads 20, -30, 0; Pitch 90 as the orientation cube's Top; one
#     click on a named view's row shows it (mitcad#5677).
#   - tools/ui-scripts/named-view-angles-uses.mitcad-ui on the block with an
#     empty drawing (tools/ui-scripts/named-view-angles-uses.json): Detail
#     changed with add_named_view replace: true, then Render Image of it
#     and a Base View along it use the changed camera.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-named-view-angles-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-named-view-angles'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'views.mitcad'
$uses = Join-Path $work 'uses.mitcad'
$output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/named-view-angles.json') --save $design
$status = $LASTEXITCODE
if ($status -eq 0) {
  $output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/named-view-angles-uses.json') --save $uses
  $status = $LASTEXITCODE
}
if ($status -ne 0) { Ui-Fail "mitcad-cli: the designs were not made: $($output -join ' / ')" }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'

# One start of MitCad on a design with a shared script; the app ends with
# it.
function Run-Phase([string]$Script, [string]$File, [string]$Description) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Script.mitcad-ui"
  Ui-StartApp $Script @('--ui=qt', '--no-mcp', '--no-native-dialogs', '--open', $File)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "${Script}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Script}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' $Description
}

Run-Phase 'named-view-angles' $design 'Edit Named View: Pitch 20, Yaw -30 kept, Cancel, Undo, saved'
Ui-ExpectLog 'Changed named view Detail: pitch 20, yaw -30, roll 0' 'OK changed Detail'
Ui-StopApp

# The view in the file: the eye 500 mm from the target, its up, and the
# height as it was.
$saved = Get-Content -Raw -Encoding UTF8 $design | ConvertFrom-Json
$view = @($saved.views | Where-Object { $_.name -eq 'Detail' })[0]
$culture = [Globalization.CultureInfo]::InvariantCulture
$place = (@($view.eye) + @($view.up) | ForEach-Object { ([double]$_).ToString('F3', $culture) }) -join ' '
$place = "$place $(([double]$view.height).ToString('G', $culture))"
if ($place -ne '264.923 -386.899 181.010 -0.171 0.296 0.940 120') { Ui-Fail "the file has Detail at '$place'" }
Write-Host 'ok   the file keeps the changed view, its distance and height'

Run-Phase 'named-view-angles-reopen' $design 'opened again: the angles read back, Pitch 90 as Top, one click shows a named view'
Ui-StopApp

Run-Phase 'named-view-angles-uses' $uses 'Render Image and Base View along a named view changed with replace'
Ui-ExpectLog 'Render image view: Detail, eye 264.923 -386.899 181.010' 'Render Image used the changed camera'
Ui-ExpectLog '"cmd":"add_drawing_view"' 'a base view placed along the changed named view'
Ui-StopApp
Write-Host 'PASS: Edit Named View, and Render Image and Base View along the edited named view'
