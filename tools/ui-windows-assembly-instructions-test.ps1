# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/MainWindowExplode.cpp app/motion/ExplodeViewDialog.cpp app/commands/ExplodeCommands.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/assembly_instructions.rs core/model-api/src/assembly_instructions core/model-api/src/drawing_explode_step.rs core/model-api/src/explode.rs
# check-all sources: tools/ui-scripts/explode-view.json tools/ui-scripts/assembly-instructions.mitcad-ui tools/ui-scripts/assembly-instructions-check.json
# Assembly instructions (mitcad#7285) in the build VM, as
# tools/ui-assembly-instructions-test.sh on Linux: the shared steps
# tools/ui-scripts/assembly-instructions.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/explode-view.json): Create Drawing's
# kind Assembly Instructions, a step's Note, Create Instructions of the
# Explode panel and a base view's Step; the saved design checked with
# assembly-instructions-check.json.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-assembly-instructions-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-assembly-instructions'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'assembly-instructions.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/explode-view.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$name = 'assembly-instructions'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$name.mitcad-ui"
Ui-StartApp $name @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(420000)) { Ui-Fail "${name}: driver timed out" }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "${name}: driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' "${name}: the shared steps"
Ui-StopApp
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/assembly-instructions-check.json') --open $design
if ($LASTEXITCODE -ne 0) { Ui-Fail "${name}: the saved design does not pass assembly-instructions-check.json" }
Write-Host 'PASS: assembly instructions made in Create Drawing and from the Explode panel, a step with a note, a base view of one step'
