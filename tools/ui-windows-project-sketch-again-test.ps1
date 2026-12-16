# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/browser/DocumentHost.hpp app/MainWindow.cpp app/commands/SketchCommands.cpp app/framework/CommandSession.cpp tools/cli tools/ui-scripts/project-sketch-again.mitcad-ui tools/ui-scripts/project-sketch-again.json
# Project Sketch Again from the Timeline's and the Browser's menus
# (mitcad#4799, follow-up of mitcad#4678) in the build VM, as
# tools/ui-project-sketch-again-test.sh on Linux: the shared steps
# tools/ui-scripts/project-sketch-again.mitcad-ui on the design mitcad-cli
# makes from tools/ui-scripts/project-sketch-again.json, in the Floating and
# the Docked layout. Each menu opens sketch mode on the child component's
# sketch and starts the panel in it, which previews the four curves added
# to the parent's sketch; OK adds them, one Undo takes them back, Cancel
# changes nothing, and a sketch of another component picked as the
# replacement is refused in words.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-project-sketch-again-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-project-sketch-again'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}

foreach ($chrome in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut "files-$chrome"
  New-Item -ItemType Directory -Force $work | Out-Null
  $design = Join-Path $work 'project-sketch-again.mitcad'
  $output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/project-sketch-again.json') --save $design
  if ($LASTEXITCODE -ne 0 -or -not (Test-Path $design)) {
    Ui-Fail "mitcad-cli: the design was not made ($chrome): $($output -join ' / ')"
  }
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_CHROME = $chrome
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/project-sketch-again.mitcad-ui'
  $env:MITCAD_TEST_STEP_MS = '100'
  Ui-StartApp "project-sketch-again-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', "--chrome=$chrome",
    '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "Project Sketch Again driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "Project Sketch Again driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'Project Sketch Again started in F2 (Sketch2) from a menu' `
    "the menus open sketch mode on the sketch and start the panel in it ($chrome)"
  Ui-ExpectLog 'Projected sketch again' "OK adds the curves ($chrome)"
  Ui-ExpectLog 'another component than the projected sketch' "a sketch of another component refused as the replacement ($chrome)"
  Ui-ExpectLog 'TestDriver: done' "Project Sketch Again from the Timeline and the Browser ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: Project Sketch Again from the Timeline and the Browser'
