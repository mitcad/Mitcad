# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowFiles.cpp app/browser/BrowserController.cpp app/commands/PlasticCommands.cpp app/resources/layout/default.json tools/cli
# check-all sources: app/files/MainWindowLibraries.cpp app/files/LibraryDialogs.cpp
# check-all sources: app/files/MainWindowLibraryManager.cpp app/library/LibraryManager.cpp
# check-all sources: app/cloud/MainWindowCloud.cpp app/web/MainWindowWeb.cpp
# The Manage tab's Recompute All, Units and Plastic Rules (mitcad#1982),
# its Libraries group's dialogs (mitcad#2774, mitcad#2776) and its Share group
# (mitcad#2777) in the build VM, as tools/ui-manage-commands-test.sh on Linux: the
# shared steps tools/ui-scripts/manage-commands.mitcad-ui on two boxes
# that mitcad-cli makes (tools/ui-scripts/manage-commands.json), each
# command run from its group's menu on the MANAGE tab.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-manage-commands-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-manage-commands'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'boxes.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/manage-commands.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/manage-commands.mitcad-ui'
# The whole layout: MitCad Cloud's entries too, available whatever this
# computer's preference says (mitcad#2988).
$env:MITCAD_CLOUD_AVAILABLE = '1'
Ui-StartApp 'manage-commands' @('--ui=qt', '--no-mcp', '--no-native-dialogs', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'Manage commands driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "Manage commands driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Recompute All: 2 features, no undo step' 'Recompute All from Manage > Design'
Ui-ExpectLog 'Units dialog opened: mm' 'Units from Manage > Design'
Ui-ExpectLog 'Added plastic feature (Plastic Rule)' 'Plastic Rules from Manage > Rules'
Ui-ExpectLog "TestDriver: dialog 'Components in This Design'" 'Components in This Design from Manage > Libraries'
Ui-ExpectLog "TestDriver: dialog 'Publish to Library'" 'Publish to Library from Manage > Libraries'
Ui-ExpectLog "TestDriver: dialog 'Library Manager'" 'Library Manager from Manage > Libraries (mitcad#2776)'
Ui-ExpectLog 'Ribbon menu MANAGE/SHARE: Publish Design to MitCad Cloud' 'Manage > Share as File > Share'
Ui-ExpectLog 'Ribbon menu disabled MANAGE/SHARE: Publish Design to MitCad Cloud' 'Publish Design to MitCad Cloud disabled in Manage > Share while MitCad Cloud is off'
Ui-ExpectLog 'TestDriver: done' 'the Manage tab runs Recompute All, Units, Plastic Rules, the library dialogs and shows Share'
Ui-StopApp
Write-Host 'PASS: the Manage tab commands'
