# SPDX-License-Identifier: MIT
# check-all sources: app/framework/PreferenceLinks.cpp app/framework/PreferenceLinks.hpp
# check-all sources: app/framework/PreferencesSearch.cpp app/framework/CommandPanel.cpp app/sketch/SketchPalette.cpp
# check-all sources: app/view/ViewController.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/preference-links.mitcad-ui tools/ui-scripts/sketch-profiles-on-open.json
# A field's preference link (mitcad#3246) in the build VM, as
# tools/ui-preference-links-test.sh on Linux: the shared steps
# tools/ui-scripts/preference-links.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/sketch-profiles-on-open.json): the Sketch
# Palette's Show profiles button opens Preferences on Sketch at Show
# profiles when a sketch opens, by a click and by Return, and the sketch
# stays open as it was left; a card's settings button (mitcad#5827):
# Extrude's, in its title row between Edit Parameters and Help, opens
# Extrude at Extrude starts with, new and edited, and the typed distance
# stays; Chamfer's opens Design at Default distance; the Selection card's
# (mitcad#6009) opens the Selection card page, by a click and, reached by
# Tab, by Space and Return (mitcad#6453). In English and in Polish.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-preference-links-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-preference-links'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'links.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-profiles-on-open.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/preference-links.mitcad-ui'
$env:MITCAD_TEST_PREFERENCES_DONE = 'Escape'
foreach ($run in @(
    @{ Name = 'preference-links-en'; Title = '^Preferences$'; Args = @('--chrome=floating') },
    @{ Name = 'preference-links-pl'; Title = '^Preferencje$'; Args = @('--chrome=docked', '--language', 'pl') })) {
  $env:MITCAD_TEST_PREFERENCES_TITLE = $run.Title
  Ui-StartApp $run.Name (@('--ui=qt', '--no-mcp', '--open', $design) + $run.Args)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "$($run.Name): preference links driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$($run.Name): preference links driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Preference page sketch opened' `
    "$($run.Name): the palette's settings button opens Preferences on Sketch"
  Ui-ExpectLog 'Preference link extrude_settings opened: extrude at preferencesExtrudeStart' `
    "$($run.Name): Extrude's settings button opens Extrude starts with"
  Ui-ExpectLog 'Preference link distance_settings opened: design at preferencesDefaultDistance' `
    "$($run.Name): Chamfer's settings button opens Default distance"
  Ui-ExpectLog 'Selection card settings at ' "$($run.Name): the Selection card shows its settings button"
  Ui-ExpectLog 'Preference link selection_card_settings opened: selection_card at selectionCardFields' `
    "$($run.Name): the Selection card's settings button opens the Selection card page"
  Ui-ExpectLog 'TestDriver: focus ring: selectionCardSettings: ' `
    "$($run.Name): Tab reaches the Selection card's settings button, which shows its focus ring"
  Ui-ExpectLog 'TestDriver: done' "$($run.Name): the sketch and the command kept their values"
  Ui-StopApp
}
Write-Host 'PASS: preference links'
