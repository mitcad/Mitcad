# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/PlaneAndConstructionColors.cpp
# check-all sources: app/view/PlaneAndConstructionColors.hpp app/view/ViewController.cpp app/sketch/SketchOverlay.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverWindowFit.cpp tools/cli
# check-all sources: tools/ui-scripts/plane-construction-colors-look.json
# check-all sources: tools/ui-scripts/plane-construction-colors-look-views.mitcad-ui
# check-all sources: tools/ui-scripts/plane-construction-colors-look-choose.mitcad-ui
# check-all sources: tools/ui-scripts/plane-construction-colors-look-fit.mitcad-ui
# Pictures of both cases reported for Plane color and Construction curve
# color (mitcad#4680, mitcad#4770) in the build VM, for a person to look
# at, and the Preferences dialog's Display and Sketch pages with the new
# rows within 1366 x 690 (their size alone: session 0's screen, 1024 x 768,
# is smaller, mitcad#6349): the scripts of
# tools/ui-plane-construction-colors-look-test.sh on Linux and
# tools/ui-macos-plane-construction-colors-look-test.sh (which tells the
# cases and the pictures' names), on the design mitcad-cli makes
# (tools/ui-scripts/plane-construction-colors-look.json), one run of
# MitCad, Floating, a fresh profile: the default colours on the light and
# the dark background, Plane color #2b323c and Construction curve color
# #20a0a0 chosen through the color dialogs (each page pictured before and
# after), the same pictures in the chosen colours, then both pages fitted,
# last, so that a page too large fails with every picture saved.
# The pictures land in <Out>\files; the pages' sizes ("TestDriver: dialog
# fits: frame ..." and the pictures' frames) and the hover cues are printed
# at the end.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-plane-construction-colors-look-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-plane-construction-colors-look'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'plane-construction-colors-look.mitcad'
$output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/plane-construction-colors-look.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the design: $($output -join ' / ')" }

# The script: the view passes once for each colour and background.
$views = Get-Content -Encoding utf8 (Join-Path $PSScriptRoot 'ui-scripts/plane-construction-colors-look-views.mitcad-ui')
function Passes([string]$Colors) {
  foreach ($background in @('light', 'dark')) {
    "set-env MITCAD_TEST_LOOK $Colors-$background"
    "set-env MITCAD_TEST_LOOK_BACKGROUND $background"
    $views
  }
}
$lines = @(
  'wait-idle'
  'expect-ever ''^View plane color: default, [1-9][0-9]* planes in #[0-9a-f]{6}$'''
  # The component active, as reported (the design stores it so; again here
  # in case the open did not).
  'model-command ''{"cmd":"activate_component","component":"Part"}'''
  'wait-idle'
  Passes 'default'
  Get-Content -Encoding utf8 (Join-Path $PSScriptRoot 'ui-scripts/plane-construction-colors-look-choose.mitcad-ui')
  Passes 'chosen'
  Get-Content -Encoding utf8 (Join-Path $PSScriptRoot 'ui-scripts/plane-construction-colors-look-fit.mitcad-ui')
)
$script = Join-Path $work 'plane-construction-colors-look.mitcad-ui'
[IO.File]::WriteAllLines($script, [string[]]$lines, (New-Object Text.UTF8Encoding $false))

$env:MITCAD_TEST_WORK = $work -replace '\\', '/'
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_PREFERENCES_DONE = 'Return' # OK of the Preferences dialog
$env:MITCAD_TEST_INPUT = $script
Ui-StartApp 'plane-construction-colors-look' @('--ui=qt', '--no-mcp', '--chrome=floating', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(720000)) { Ui-Fail 'plane and construction colors look driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "plane and construction colors look driver failed (exit code $exitCode)"
}
foreach ($colors in @('default', 'chosen')) {
  foreach ($background in @('light', 'dark')) {
    foreach ($case in @('reporter', 'reporter-hover-offset-plane', 'reporter-hover-xy',
                        'commenter-hide-planes-on', 'commenter-hide-planes-off')) {
      $picture = Join-Path $work "$colors-$background-$case.png"
      if (-not (Test-Path $picture) -or (Get-Item $picture).Length -eq 0) { Ui-Fail "no picture $picture" }
    }
  }
}
foreach ($name in @('settings-display-default', 'settings-display-chosen', 'settings-sketch-default',
                    'settings-sketch-chosen')) {
  $picture = Join-Path $work "$name.png"
  if (-not (Test-Path $picture) -or (Get-Item $picture).Length -eq 0) { Ui-Fail "no picture $picture" }
}
Ui-ExpectLog 'Preferences: plane color #2b323c' 'Plane color saved'
Ui-ExpectLog 'Preferences: construction curve color #20a0a0' 'Construction curve color saved'
Ui-ExpectLog 'TestDriver: done' 'both cases pictured in both colours on both backgrounds, both pages within 1366 x 690'
if (@(Ui-LogLines | Where-Object { $_.StartsWith('TestDriver: FAIL line ') }).Count -gt 0) {
  Ui-Fail 'a step of the driver failed'
}
Write-Host '--- the Preferences dialog as pictured and fitted (frame sizes in pixels)'
Ui-LogLines | Where-Object { $_ -match 'TestDriver: (dialog fits|screenshot-dialog of)' } | ForEach-Object { Write-Host "     $_" }
Write-Host '--- the plane pick hover cues'
Ui-LogLines | Where-Object { $_.StartsWith('View plane hover cue: ') } | Group-Object | Sort-Object Name |
  ForEach-Object { Write-Host "     $($_.Count) $($_.Name)" }
Write-Host "pictures in $work"
Ui-Finish 'UI plane and construction curve colors look'
