# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowClipboardKeys.cpp app/MainWindowContextMenu.cpp app/MainWindow.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp app/framework/KeyPosition.cpp
# check-all sources: app/sketch/SketchClipboard.cpp app/files/LockController.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/model-clipboard-keys.mitcad-ui tools/ui-scripts/model-clipboard-keys.json
# check-all sources: tools/ui-scripts/model-clipboard-keys-owner.json
# The Copy and Paste keys of components and bodies (mitcad#6585) in the
# build VM: the shared steps tools/ui-scripts/model-clipboard-keys.mitcad-ui,
# as tools/ui-model-clipboard-keys-test.sh runs them on Linux.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-model-clipboard-keys-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-model-clipboard-keys'),
  [string]$QtBin = '')
# The read-only window's design is one that another computer edits.
$env:MITCAD_DESIGN_LOCKS = '1'
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'model-clipboard-keys.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/model-clipboard-keys.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
Copy-Item (Join-Path $PSScriptRoot 'ui-scripts/model-clipboard-keys-owner.json') (Join-Path $work 'owner.json')
$env:MITCAD_TEST_WORK = $work -replace '\\', '/'
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/model-clipboard-keys.mitcad-ui'
Ui-StartApp 'model-clipboard-keys' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(170000)) { Ui-Fail 'the clipboard keys driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the clipboard keys driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Pasted 2 components as one step' 'Ctrl+V pastes two components, one undo step'
Ui-ExpectLog 'TestDriver: quit' 'every step ran'
Ui-StopApp
Write-Host 'PASS: Copy and Paste keys of components and bodies'
