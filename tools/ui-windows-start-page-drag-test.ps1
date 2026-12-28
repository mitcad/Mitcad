# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartCardDrag.hpp app/files/StartBrowser.cpp app/MainWindowStart.cpp
# check-all sources: app/projects/MainWindowProjectsPanel.cpp core/vcs tools/cli
# check-all sources: tools/ui-scripts/start-page.json tools/ui-scripts/start-page-drag.mitcad-ui
# A project design's card dragged onto a folder on the Start page
# (mitcad#7379, cloud report #2580, reported on Windows) in the build VM, as
# tools/ui-start-page-drag-test.sh on Linux: the shared steps
# tools/ui-scripts/start-page-drag.mitcad-ui, in the Floating and the Docked
# layout, on one Local project with plate and bracket at its top,
# parts/bracket and parts/sub/pin.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-start-page-drag-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-start-page-drag'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
# A run before left its project there (a project is not made twice).
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
if (Test-Path $work) { Ui-Fail "the work folder of a run before is still there: $work" }
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'

# The project: one design made, the others its copies.
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig "[user]`n`tname = Windows Tester`n`temail = windows@example.invalid`n[init]`n`tdefaultBranch = main`n"
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
foreach ($name in 'EMAIL', 'GIT_AUTHOR_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_NAME', 'GIT_COMMITTER_EMAIL') {
  Remove-Item "env:$name" -ErrorAction SilentlyContinue
}
$projects = Join-Path $work 'projects'
$env:MITCAD_PROJECTS_DIR = $projects
$shop = Join-Path $projects 'Shop'
New-Item -ItemType Directory -Force (Join-Path $shop 'parts\sub') | Out-Null
function Invoke-Cli([string[]]$Arguments) {
  $output = Ui-Run $Cli @Arguments
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli $($Arguments -join ' '): $($output -join ' / ')" }
}
$plate = Join-Path $shop 'plate.mitcad'
Invoke-Cli @('run', (Join-Path $PSScriptRoot 'ui-scripts/start-page.json'), '--save', $plate)
foreach ($name in 'bracket', 'parts\bracket', 'parts\sub\pin') {
  Copy-Item $plate (Join-Path $shop "$name.mitcad")
}
Invoke-Cli @('project', 'create', $shop, '--author', 'Windows Tester <windows@example.invalid>')
Write-Host 'ok   the project is made'

$env:MITCAD_START_PAGE = '1'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/start-page-drag.mitcad-ui'

# One start of MitCad with the shared steps; the app ends with them.
function Run-Layout([string]$Name) {
  Ui-StartApp "start-page-drag-$Name" @('--ui=qt', '--no-mcp', "--chrome=$Name")
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "${Name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Start page moved: Shop/plate.mitcad to Shop/parts/sub/plate.mitcad' "${Name}: a row dropped on the folder tree"
  Ui-ExpectLog 'TestDriver: done' "${Name}: the steps"
}

Run-Layout 'floating'
Run-Layout 'docked'
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_START_PAGE -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_PROJECTS_DIR -ErrorAction SilentlyContinue
Ui-StopApp
Write-Host 'PASS: the Start page: a design dragged onto a folder of its project'
