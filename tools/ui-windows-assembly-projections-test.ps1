# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/files/MainWindowEditInPlace.cpp app/MainWindow.cpp
# check-all sources: app/MainWindowContextMenu.cpp app/sketch/SketchController.cpp tools/cli
# Assembly projections (mitcad#3557, follow-up of mitcad#3496), the steps
# of tools/ui-assembly-projections-test.sh
# (tools/ui-scripts/assembly-projections.mitcad-ui) in the Floating and the
# Docked layout: a part edited in place projects the plate of its assembly
# with Link to Assembly (hidden until a pick of the assembly); Freeze
# Projection in the SKETCH tab's MODIFY menu and, with Update Assembly
# Projections, in the projected line's context menu; Update Assembly
# Projections from the command search; Freeze Projection and its Undo.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-assembly-projections'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}

foreach ($chrome in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut "files-$chrome"
  New-Item -ItemType Directory -Force $work | Out-Null
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/edit-in-place-part.json') --save (Join-Path $work 'part.mitcad')
  if ($LASTEXITCODE -ne 0) { Ui-Fail "the part fixture ($chrome)" }
  # The holder made in the part's folder: the link is part.mitcad.
  Push-Location $work
  try {
    & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/edit-in-place-holder.json') --save (Join-Path $work 'holder.mitcad')
    if ($LASTEXITCODE -ne 0) { Ui-Fail "the holder fixture ($chrome)" }
  } finally {
    Pop-Location
  }
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/assembly-projections.mitcad-ui'
  $env:MITCAD_TEST_STEP_MS = '100'
  Ui-StartApp "assembly-projections-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', "--chrome=$chrome",
    '--open', (Join-Path $work 'holder.mitcad'))
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(360000)) { Ui-Fail "the assembly projections driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the assembly projections driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog "Project with Options$([char]0x2026): Link to Assembly = on" "Link to Assembly shown and checked ($chrome)"
  Ui-ExpectLog 'Update Assembly Projections from holder.mitcad: 0 sketches updated' `
    "Update Assembly Projections from the command search ($chrome)"
  Ui-ExpectLog 'Froze projected geometry: ' "Freeze Projection from the context menu ($chrome)"
  Ui-ExpectLog 'TestDriver: quit' "the menus, the update, Freeze Projection and Undo ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: Assembly projections'
