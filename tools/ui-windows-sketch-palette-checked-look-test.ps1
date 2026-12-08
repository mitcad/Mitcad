# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchPalette.cpp app/sketch/SketchPalette.hpp app/sketch/PaletteFamilyButton.cpp
# check-all sources: app/sketch/PaletteSymbolFilter.cpp app/framework/GlassCard.cpp app/framework/AppTheme.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-palette-checked-look.mitcad-ui tools/ui-scripts/sketch-blend-curve.json
# The Sketch Palette's checked buttons (mitcad#3709) in the build VM, as
# tools/ui-sketch-palette-checked-look-test.sh on Linux: the shared steps
# tools/ui-scripts/sketch-palette-checked-look.mitcad-ui on the design
# that mitcad-cli makes (tools/ui-scripts/sketch-blend-curve.json), in the
# Docked and the Floating layout, in the light and the dark theme, with
# Windows 11's own style (the VM's default, the reported case, which had
# filled the Docked palette's checked buttons in the accent colour and
# hidden their icons). For a family's variant (Rectangles > 2-Point Rounded
# Rectangle), Point, Center to Center Slot and Tangent the palette logs the
# button drawn with its icon inside the accent outline, no fill.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sketch-palette-checked-look-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-palette-checked-look'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'palette-checked-look.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-blend-curve.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sketch-palette-checked-look.mitcad-ui'
# The scheme the theme asks for, not the one a test variable would force.
Remove-Item Env:MITCAD_TEST_COLOR_SCHEME -ErrorAction SilentlyContinue
$ini = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
$baseIni = @(Get-Content $ini)

foreach ($run in @('docked light', 'docked dark', 'floating light', 'floating dark')) {
  $layout, $theme = $run -split ' '
  $name = "palette-checked-look-$layout-$theme"
  Write-Host "=== The $layout layout, the $theme theme"
  # Written afresh for each start: one [appearance] group (mitcad#2196).
  Set-Content -Encoding ascii $ini ($baseIni + @('[appearance]', "theme=$theme", 'ribbonLabels=icons'))
  $env:MITCAD_TEST_PALETTE_THEME = $theme
  Ui-StartApp $name @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "${name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${name}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog "Theme: $theme (preference" "${name}: the $theme theme is taken"
  Ui-ExpectLog 'TestDriver: done' "${name}: the shared steps ran to their end"
  # The palette's own lines (the driver's trace of the steps quotes them
  # too, so a line must start with them).
  $lines = @(Ui-LogLines)
  foreach ($button in @('paletteFamily_Rectangles', 'paletteCreate_sketch.point', 'paletteCreate_sketch.slot',
                        'palette_sketch.constraint.tangent')) {
    $look = "Palette $button checked look: outline accent yes, fill accent no, icon shown yes"
    if (-not ($lines | Where-Object { $_.StartsWith($look) })) {
      Ui-Fail "${name}: $button is not drawn with its icon inside the accent outline"
    }
    Write-Host "ok   ${name}: $button shows its icon inside the accent outline, no fill"
  }
  Ui-StopApp
}
Remove-Item Env:MITCAD_TEST_PALETTE_THEME -ErrorAction SilentlyContinue
Write-Host 'PASS: the Sketch Palette''s checked buttons show their icons inside the accent outline, Docked and Floating, light and dark'
