# SPDX-License-Identifier: MIT
# check-all sources: app/browser app/MainWindow.cpp app/files/MainWindowLinks.cpp app/framework/TestDriver.cpp tools/cli
# Delete of a selection that belongs in part to linked designs (mitcad#7409,
# cloud report #2523) on Windows, in both layouts: the shared steps
# tools/ui-scripts/delete-linked-selection.mitcad-ui, as
# tools/ui-delete-linked-selection-test.sh runs them on Linux.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-delete-linked-selection'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$scripts = Join-Path $PSScriptRoot 'ui-scripts'
$tool = (Resolve-Path $Cli).Path
$holder = Join-Path $work 'holder.mitcad'
# Made in the folder of the two linked designs: the links are their names.
Push-Location $work
try {
  foreach ($design in @(
      @('linked-subassembly-edit-sub.json', 'sub.mitcad'),
      @('delete-linked-selection-common.json', 'common.mitcad'),
      @('delete-linked-selection-holder.json', 'holder.mitcad'))) {
    $output = Ui-Run $tool run (Join-Path $scripts $design[0]) --save (Join-Path $work $design[1])
    if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: $($design[1]) was not made: $($output -join ' / ')" }
  }
} finally {
  Pop-Location
}
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_INPUT = Join-Path $scripts 'delete-linked-selection.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '100'
foreach ($layout in @('floating', 'docked')) {
  Ui-StartApp "delete-linked-selection-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $holder)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "${layout}: linked selection delete driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${layout}: linked selection delete driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${layout}: what goes and what stays asked once, Cancel, one Undo, nothing deleted said"
}
Ui-StopApp
Write-Host 'PASS: linked selection Delete'
