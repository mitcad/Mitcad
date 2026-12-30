# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WingStructureParts.cpp app/commands/WingStructurePartsDefinition.cpp app/commands/WingStructureInputs.cpp
# check-all sources: app/commands/WingStructureCommand.cpp app/commands/WingStructureDefinition.cpp
# check-all sources: app/files/WingPartsDialog.cpp app/files/MainWindowWingParts.cpp core/model-api/src/wing_production.rs
# check-all sources: tools/ui-scripts/wing-production.mitcad-ui tools/ui-scripts/wing-production-edit.mitcad-ui
# check-all sources: tools/ui-scripts/wing-production.json tools/ui-scripts/wing-production-parts.json
# What a wing has round its ribs and spars, and the list of its parts
# (mitcad#7785), on Mesa's software renderer, as
# tools/ui-wing-production-test.sh does on Linux: the shared steps
# tools/ui-scripts/wing-production.mitcad-ui in the Floating layout and
# wing-production-edit.mitcad-ui in the Docked one.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-wing-production-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-wing-production'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
# A folder of this run: an older run's designs and files stay out of it.
$work = Join-Path $script:UiOut ('files-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
foreach ($folder in @('floating/parts', 'docked')) {
  New-Item -ItemType Directory -Force (Join-Path $work $folder) | Out-Null
}
$made = Join-Path $work 'floating/wing-production.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/wing-production.json') --save $made
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the wing of the test was not made' }
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/wing-production-parts.json') --open $made --save (Join-Path $work 'docked/wing-production.mitcad')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the wing of the test with its parts was not made' }
$scripts = @{ floating = 'wing-production.mitcad-ui'; docked = 'wing-production-edit.mitcad-ui' }
foreach ($chrome in @('floating', 'docked')) {
  $env:MITCAD_TEST_WORK = Join-Path $work $chrome
  $env:MITCAD_TEST_STEP_MS = '50'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$($scripts[$chrome])"
  Ui-StartApp "wing-production-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', '--no-native-dialogs', "--chrome=$chrome", '--open', (Join-Path $env:MITCAD_TEST_WORK 'wing-production.mitcad'))
  # The handle read while the app runs: without it ExitCode stays empty
  # after the exit (Start-Process -PassThru).
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "the wing production driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the wing production driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "a wing's parts made or edited in its panel and listed ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: wing production'
