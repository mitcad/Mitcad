# SPDX-License-Identifier: MIT
# check-all sources: app/framework/DesignWindows.cpp app/framework/DesignWindows.hpp app/ViewerVisibility.cpp
# check-all sources: app/DocumentFrame.cpp app/WindowManager.cpp app/browser/BrowserController.cpp
# check-all sources: app/browser/ParametersDialog.cpp app/print/MaterialsDialog.cpp tools/cli
# check-all sources: app/MainWindowPanelLayouts.cpp app/framework/TestDriver.cpp app/framework/WindowStyle.cpp
# check-all sources: tools/ui-scripts/design-tab-windows.mitcad-ui tools/ui-scripts/parameters-window-place.json
# check-all sources: tools/ui-scripts/parameter-tabs.json
# A design's modeless windows go and come with its tab, and an open
# Parameters window shows the design in sight (mitcad#6691, GitHub
# mitcad/Mitcad#1932) in the build VM, as tools/ui-design-tab-windows-test.sh
# on Linux: the shared steps tools/ui-scripts/design-tab-windows.mitcad-ui,
# Floating, then Docked, each with a new user's settings.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-design-tab-windows-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-design-tab-windows'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{} -StepPause 0
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/parameters-window-place.json') --save (Join-Path $work 'bracket.mitcad')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'bracket.mitcad was not made' }
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/parameter-tabs.json') --save (Join-Path $work 'screws.mitcad')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'screws.mitcad was not made' }
# Forward slashes, as the app writes paths.
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/design-tab-windows.mitcad-ui'
# No project folder of the user's: the page's projects stay empty.
$env:MITCAD_PROJECTS_DIR = Join-Path $work 'projects'
New-Item -ItemType Directory -Force $env:MITCAD_PROJECTS_DIR | Out-Null
$env:MITCAD_START_PAGE = '1'

foreach ($chrome in 'floating', 'docked') {
  Write-Host "--- $chrome"
  # A new user's settings: none that the run before left.
  Set-Content -Encoding ascii (Join-Path $script:UiSettings 'Mitcad\Mitcad.ini') ''
  Ui-StartApp "design-tab-windows-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome")
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "${chrome}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    # The step too: the app logs more lines as it ends than Ui-Fail shows.
    Ui-Fail "${chrome}: the driver failed (exit code $exitCode): $(Ui-LastLineWith 'TestDriver: FAIL' -Start)"
  }
  if (@(Ui-LogLines | Where-Object { $_.StartsWith('TestDriver: FAIL') }).Count -gt 0) {
    Ui-Fail "${chrome}: a failed driver step: $(Ui-LastLineWith 'TestDriver: FAIL' -Start)"
  }
  Ui-ExpectLog 'TestDriver: done' "${chrome}: the windows go with the tab of their design"
}

Remove-Item Env:MITCAD_START_PAGE -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_PROJECTS_DIR -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows windows of a design go with its tab'
