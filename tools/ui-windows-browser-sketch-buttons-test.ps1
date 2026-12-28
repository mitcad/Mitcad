# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserPanel.hpp app/browser/BrowserController.cpp
# check-all sources: app/browser/BrowserPreferences.cpp app/browser/BrowserPreferences.hpp app/view/ViewController.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/browser-sketch-buttons.mitcad-ui tools/ui-scripts/browser-sketch-buttons.json
# Sketch buttons on the Browser's feature rows (mitcad#3199) in the build VM,
# as tools/ui-browser-sketch-buttons-test.sh on Linux: the shared steps
# tools/ui-scripts/browser-sketch-buttons.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/browser-sketch-buttons.json): off by
# default; on, a button for each sketch on the folded feature rows, none on
# a feature without sketches, the list's button on a row too narrow for a
# button each; a double-click opens a sketch, a right click gives its menu,
# the list and Alt+Down choose one; with a single click chosen, a click
# opens it; with the eyes on (mitcad#7398), a click on the eye after a
# button shows or hides its sketch; off again, no buttons.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-browser-sketch-buttons-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-browser-sketch-buttons'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'buttons.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/browser-sketch-buttons.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/browser-sketch-buttons.mitcad-ui'
Ui-StartApp 'browser-sketch-buttons' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'browser sketch buttons driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "browser sketch buttons driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Browser sketch buttons on, open with a double-click' 'the buttons turned on in Preferences, applied at once'
Ui-ExpectLog 'Browser sketch buttons Root/Features/Extrude1: Sketch1' 'a button on a feature with one sketch'
Ui-ExpectLog 'Browser sketch buttons Root/Features/Extrude2: Sketch1' 'and on the other feature of the shared sketch'
$fillet = @(Ui-LogLines | Where-Object { $_.StartsWith('Browser sketch buttons Root/Features/Fillet1') }).Count
if ($fillet -ne 0) { Ui-Fail 'Fillet1, which uses no sketch, has a button' }
Write-Host 'ok   no button on a feature without sketches'
Ui-ExpectLog 'Browser sketch button open Root/Features/Extrude2/Sketch1' 'a double-click on a button opens its sketch'
Ui-ExpectLog 'Browser sketch button menu Root/Features/Sweep1/Sketch2' "a right click gives the sketch row's menu"
Ui-ExpectLog 'Editing sketch F5 (Sketch3)' "the list's choice opens its sketch"
Ui-ExpectLog 'Browser sketch list Root/Features/Sweep1: ' 'Alt+Down shows the list'
Ui-ExpectLog 'Browser sketch buttons on, open with a single click' 'a single click chosen in Preferences'
Ui-ExpectLog 'Browser sketch button open Root/Features/Extrude1/Sketch1' 'a single click opens the sketch'
Ui-ExpectLog 'Browser sketch eye click Root/Features/Extrude1/Sketch1' "a click on a button's eye shows and hides the sketch"
Ui-ExpectLog 'Browser sketch buttons off, open with a single click' 'turned off again'
Ui-ExpectLog 'TestDriver: done' 'the feature rows open their sketches from their buttons'
Ui-StopApp
Write-Host 'PASS: browser sketch buttons'
