# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/RememberedValues.cpp app/framework/TestDriver.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-offset-construction.mitcad-ui tools/ui-scripts/sketch-offset-construction.json
# Offset's Maintain Source Construction Mode (mitcad#3835, mitcad#3949) on
# Windows: the input script
# tools/ui-scripts/sketch-offset-construction.mitcad-ui of
# tools/ui-sketch-offset-construction-test.sh (Linux), with the same
# START_* and END_* steps, in three starts of the app that share one
# settings folder:
#   1. Floating, fresh settings: the check starts off, nothing remembered;
#      turned on, the construction circle's preview is a construction
#      circle, OK; Offset again starts with it on, and a Cancel with it off
#      keeps nothing; the ordinary line's copy is ordinary, OK with it on.
#   2. Docked, a new start: the check starts on, as the last OK left it;
#      the same steps, the line's OK with it off.
#   3. Floating, a new start: the check starts off, as the last OK left it.
# The test library starts panels from their defaults
# (MITCAD_REMEMBER_PANEL_VALUES=0); this test turns the remembered values
# on, in the settings of its own that Ui-Init makes (Mitcad\Mitcad.ini).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sketch-offset-construction-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-offset-construction'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
# Remembered values on for this test (the library leaves a set value).
$env:MITCAD_REMEMBER_PANEL_VALUES = '1'
Ui-Init $App $Out $QtBin @{}
$settings = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
$source = Get-Content (Join-Path $PSScriptRoot 'ui-scripts/sketch-offset-construction.mitcad-ui')

$checkClick = "click-logged '^Panel Offset input keep_construction at '"
$remembered = 'Panel Offset keep_construction: remembered'

# Offset-Run name start end arguments: the script's steps in one layout on
# a new copy of the design. Start is how the check starts: fresh (off,
# nothing remembered), on or off (remembered); end is how the line's OK
# leaves it: on or off. A failed start ends the test (Ui-Fail), as on
# Linux: the next one would start from what it left.
function Offset-Run([string]$Name, [string]$Start, [string]$End, [string[]]$Arguments) {
  Write-Host "=== Offset's Maintain Source Construction Mode, $Name"
  $files = Join-Path $script:UiOut $Name
  New-Item -ItemType Directory -Force $files | Out-Null
  if ($Start -eq 'fresh') { $startRemembered = "expect-no-log '^$remembered'" }
  else { $startRemembered = "wait-log '^$remembered $Start" + '$' + "'" }
  if ($Start -eq 'on') {
    $startPreview = 'wait-idle'
    $startTurnOn = 'wait-idle'
  } else {
    $startPreview = 'wait-log ''^Preview Offset construction: none$'''
    $startTurnOn = $checkClick
  }
  if ($End -eq 'off') { $endTurnOff = $checkClick } else { $endTurnOff = 'wait-idle' }
  # Whole lines replaced, as the Linux wrapper's sed does.
  $steps = @{
    'ENTER_SKETCH' = "dblclick-logged '^Timeline Sketch1 at '"
    'START_REMEMBERED' = $startRemembered
    'START_PREVIEW' = $startPreview
    'START_TURN_ON' = $startTurnOn
    'END_TURN_OFF' = $endTurnOff
  }
  $lines = foreach ($line in $source) {
    if ($steps.ContainsKey($line)) { $steps[$line] } else { $line }
  }
  $workflow = Join-Path $files 'offset.mitcad-ui'
  Set-Content -Encoding ascii $workflow $lines
  $design = Join-Path $files 'offset.mitcad'
  $made = & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-offset-construction.json') --save $design
  if ($LASTEXITCODE -ne 0 -or -not (Test-Path $design)) { Ui-Fail "${Name}: the design was not made: $($made -join ' / ')" }
  $env:MITCAD_TEST_WORK = $files
  $env:MITCAD_TEST_INPUT = $workflow
  $env:MITCAD_TEST_STEP_MS = '100'
  Ui-StartApp "offset-construction-$Name" (@('--ui=qt', '--no-mcp') + $Arguments + @('--open', $design))
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "${Name}: the Offset driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: the Offset driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Offset: Maintain Source Construction Mode = off' "${Name}: the check turned off before a Cancel"
  Ui-ExpectLog 'TestDriver: done' `
    "${Name}: construction copies of construction curves, the check kept by OK and not by Cancel"
  # The driver traces each input, the script's expect-never line with
  # 'TestDriver: FAIL' too: only a line that starts with it is a failure.
  if ("$(Ui-LogText)" -match '(?m)^TestDriver: FAIL(\s|$)') { Ui-Fail "${Name}: a step failed" }
  Ui-StopApp
  # QSettings writes the key under [commands] as
  # 'sketch.offset\keep_construction' (a backslash between its parts).
  if (-not (Test-Path $settings) -or
      -not (Select-String -Path $settings -Pattern "^sketch\.offset\\keep_construction=$End$" -Quiet)) {
    Ui-Fail "${Name}: the settings do not keep the check $End (commands/sketch.offset/keep_construction)"
  }
  Write-Host "ok   ${Name}: the settings keep commands/sketch.offset/keep_construction=$End"
}

Offset-Run 'Floating' 'fresh' 'on' @('--chrome=floating')
Offset-Run 'Docked' 'on' 'off' @('--chrome=docked')
Offset-Run 'Floating-again' 'off' 'off' @('--chrome=floating')
Remove-Item Env:MITCAD_REMEMBER_PANEL_VALUES -ErrorAction SilentlyContinue
Write-Host "PASS: UI sketch Offset's Maintain Source Construction Mode"
