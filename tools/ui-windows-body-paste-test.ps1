# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/MainWindowContextMenu.cpp app/framework/TestDriver.cpp tools/cli
# Copy and Paste of bodies between designs (mitcad#4094) in the build VM, as
# tools/ui-body-paste-test.sh on Linux: the shared steps
# tools/ui-scripts/body-paste.mitcad-ui on the designs that mitcad-cli makes
# (tools/ui-scripts/body-paste-library.json and body-paste-plate.json), in
# the Floating and the Docked layout: a screw body and a nut's occurrence
# copied in one design window paste into another window's active component
# as two bodies at the same relative placement, Move/Copy places them,
# Combine cuts with them, Undo takes the paste back in one step and the
# design copied from does not change; an occurrence copied alone pastes as
# its body.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-body-paste-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-body-paste'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}

foreach ($layout in @('floating', 'docked')) {
  Write-Host "=== Copy and Paste of bodies between designs, $layout"
  $work = Join-Path $script:UiOut "files-$layout"
  New-Item -ItemType Directory -Force $work | Out-Null
  $library = Join-Path $work 'library.mitcad'
  $plate = Join-Path $work 'plate.mitcad'
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/body-paste-library.json') --save $library
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'the library design was not made' }
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/body-paste-plate.json') --save $plate
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'the plate design was not made' }
  $env:MITCAD_TEST_WORK = $work -replace '\\', '/'
  $env:MITCAD_TEST_STEP_MS = '100'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/body-paste.mitcad-ui'
  Ui-StartApp "body-paste-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $library)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "${layout}: the body paste driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${layout}: the body paste driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Copied bodies for a paste: 2 (Screw, Nut)' "${layout}: the screw and the nut copied in the library"
  Ui-ExpectLog 'Placed 2 pasted bodies (Paste 2 Bodies)' "${layout}: pasted into the other design and placed"
  Ui-ExpectLog 'Undo: Paste 2 Bodies' "${layout}: Undo takes the paste back in one step"
  Ui-ExpectLog 'Paste of 1 copied bodies cancelled' "${layout}: the nut's occurrence pasted as its body"
  Ui-ExpectLog 'TestDriver: quit' "${layout}: every step ran"
  Ui-StopApp
}
Write-Host 'PASS: Copy and Paste of bodies between designs'
