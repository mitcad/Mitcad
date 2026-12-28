# SPDX-License-Identifier: MIT
# check-all sources: app/files app/MainWindow.cpp app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp app/framework/MessageBand.cpp app/framework/Ribbon.cpp tools/cli
# Linked component editing started from the Browser and the linked-source
# notice (mitcad#3617), the steps of tools/ui-linked-edit-entry-test.sh
# (tools/ui-scripts/linked-edit-entry.mitcad-ui): the linked row's disabled
# radio button, its menu's Edit in Place then Open Linked Design, Finish Edit
# in Place in the toolbar, the refused edit's notice with Edit in Place
# beside Open Linked Design in a narrow window, the row's Edit in Place
# button and the Assembly preset's double-click with the preference on. Here
# in the Docked layout: the notice's buttons are the status bar's.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-linked-edit-entry'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/edit-in-place-part.json') --save (Join-Path $work 'part.mitcad')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'linked edit entry part fixture creation failed' }
# The holder made in the part's folder: the link is part.mitcad.
Push-Location $work
try {
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/linked-edit-entry-holder.json') --save (Join-Path $work 'holder.mitcad')
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'linked edit entry holder fixture creation failed' }
} finally {
  Pop-Location
}
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/linked-edit-entry.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '100'
Ui-StartApp 'linked-edit-entry' @('--ui=qt', '--no-mcp', '--no-recovery', '--open', (Join-Path $work 'holder.mitcad')) -Docked
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(360000)) { Ui-Fail 'linked edit entry driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "linked edit entry driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: quit' 'linked row control, menu, notice and toolbar Finish start and finish one Edit in Place'
Ui-StopApp
Write-Host 'PASS: linked edit entry'
