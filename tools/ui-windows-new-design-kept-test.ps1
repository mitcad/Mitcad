# SPDX-License-Identifier: MIT
# check-all sources: app/WindowManager.cpp app/WindowManager.hpp app/MainWindow.cpp app/MainWindowStart.cpp
# check-all sources: app/DocumentFrame.cpp app/files/MainWindowFiles.cpp app/files/MainWindowOpenSave.cpp
# check-all sources: app/framework/QuickAccessGroup.cpp app/framework/TestDriverDocuments.cpp
# check-all sources: tools/ui-scripts/new-design-kept.mitcad-ui tools/ui-scripts/start-page.json tools/cli
# A design made with New Design stays open when another design is opened
# (mitcad#6295, GitHub mitcad/Mitcad#1892) on Windows, as
# tools/ui-new-design-kept-test.sh on Linux: the shared driver script
# tools/ui-scripts/new-design-kept.mitcad-ui from the Start page at launch,
# Floating, then Docked, each with a new user's settings.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-new-design-kept-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-new-design-kept'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{} -StepPause 0
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
foreach ($name in 'a', 'b', 'c', 'd') {
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/start-page.json') --save (Join-Path $work "open-$name.mitcad")
  if ($LASTEXITCODE -ne 0) { Ui-Fail "open-$name.mitcad was not made" }
}
# Forward slashes, as the app writes paths.
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/new-design-kept.mitcad-ui'
# No project folder of the user's: the page's projects stay empty.
$env:MITCAD_PROJECTS_DIR = Join-Path $work 'projects'
New-Item -ItemType Directory -Force $env:MITCAD_PROJECTS_DIR | Out-Null
$env:MITCAD_START_PAGE = '1'

foreach ($chrome in 'floating', 'docked') {
  Write-Host "--- $chrome"
  # A new user's settings: none that the run before left.
  Set-Content -Encoding ascii (Join-Path $script:UiSettings 'Mitcad\Mitcad.ini') ''
  Ui-StartApp "new-design-kept-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome")
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "${chrome}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the driver failed (exit code $exitCode)"
  }
  if (@(Ui-LogLines | Where-Object { $_.StartsWith('TestDriver: FAIL') }).Count -gt 0) {
    Ui-Fail "${chrome}: a failed driver step"
  }
  Ui-ExpectLog 'TestDriver: done' "${chrome}: the steps"
  Ui-ExpectLog "Document tabs shown: 'Untitled' 'open-a'" "${chrome}: the new design's tab beside the recent design's"
}

Remove-Item Env:MITCAD_START_PAGE -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_PROJECTS_DIR -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows New Design kept when another design is opened'
