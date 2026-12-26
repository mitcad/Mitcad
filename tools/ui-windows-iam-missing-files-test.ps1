# SPDX-License-Identifier: MIT
# check-all sources: app/files/F3dImport.cpp app/files/MissingFilesDialog.cpp app/files/IamMissingFiles.cpp
# check-all sources: app/files/MainWindowMissingFiles.cpp app/browser/BrowserController.cpp core/ffi-imports/src/iam_import.rs
# check-all sources: tools/ui-scripts/iam-missing-files-locate.mitcad-ui tools/ui-scripts/iam-missing-files-dialog.mitcad-ui
# check-all sources: tools/ui-scripts/iam-missing-files-remembered.mitcad-ui
# Missing files of an .iam import (mitcad#2658) in the build VM, as
# tools/ui-iam-missing-files-test.sh on Linux: the shared input scripts
# tools/ui-scripts/iam-missing-files-*.mitcad-ui on the files test_exchange
# writes (--write-iam: the test project, whose part missing.ipt is not in
# it; --write-iam-moved: that part moved and renamed out of it): --open of
# top.iam and Locate Missing File... of the empty component; File > Import
# with the Missing Files dialog's Skip, Browse..., Search Folder... and
# Import; File > Import again, the searched folder remembered. The settings
# stay between the runs.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-iam-missing-files-test.ps1 -App build\dev\mitcad.exe [-TestExchange build\dev\core\test_exchange.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$TestExchange = '',
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-iam-missing-files'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
if (-not $TestExchange) { $TestExchange = Join-Path (Split-Path $script:UiApp) 'test_exchange.exe' }
if (-not (Test-Path $TestExchange)) { Ui-Fail "no $TestExchange" }
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
& $TestExchange --write-iam (Join-Path $work 'iam')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the test assemblies were not written' }
& $TestExchange --write-iam-moved (Join-Path $work 'moved')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the moved part was not written' }
$env:MITCAD_TEST_WORK = $work -replace '\\', '/'
$env:MITCAD_TEST_STEP_MS = '100'

# Runs the application with a shared script and waits for its driver.
function Run-Script([string]$Name, [string]$Script, [string[]]$Arguments, [string]$What) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Script"
  # Qt's own file dialogs, so that the scripts type their paths.
  Ui-StartApp $Name (@('--ui=qt', '--no-mcp', '--no-native-dialogs') + $Arguments)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(600000)) { Ui-Fail "$What driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$What driver failed (exit code $exitCode)"
  }
}

Run-Script 'iam-missing-files-locate' 'iam-missing-files-locate.mitcad-ui' @('--open', (Join-Path $work 'iam\top.iam')) 'Locate Missing File'
Ui-ExpectLog 'TestDriver: done' 'the empty component of missing.ipt filled from bracket.ipt'
foreach ($line in (Ui-LogLines)) { if ($line -like 'Locate Missing File of *') { Write-Host "     $line" } }
Ui-StopApp
Run-Script 'iam-missing-files-dialog' 'iam-missing-files-dialog.mitcad-ui' @() 'the Missing Files dialog'
Ui-ExpectLog 'TestDriver: done' 'Skip, Browse, Search Folder and Import of the Missing Files dialog'
foreach ($line in (Ui-LogLines)) { if ($line -like 'Missing Files*') { Write-Host "     $line" } }
Ui-StopApp
Run-Script 'iam-missing-files-remembered' 'iam-missing-files-remembered.mitcad-ui' @() 'the remembered folder'
Ui-ExpectLog 'TestDriver: done' 'the folder searched before found the part, nothing asked'
Ui-StopApp
Write-Host 'PASS: missing files of an .iam import'
