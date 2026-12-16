# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowStart.cpp app/framework/Ribbon.cpp app/projects/MainWindowProjectsPanel.cpp
# check-all sources: app/projects/ProjectsPanel.cpp app/files/StartPage.cpp app/WindowManager.cpp app/DocumentFrame.cpp
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/start-page-new-design.mitcad-ui tools/cli
# New Design and Ctrl+N on the Start page after several returns to it in a
# project session (mitcad#5067, MitCad Cloud report 1947, reported on
# Windows) in the build VM, as tools/ui-start-page-new-design-test.sh on
# Linux: the shared driver script
# tools/ui-scripts/start-page-new-design.mitcad-ui on a Local project of the
# projects folder with Design1 and Design2 made with mitcad-cli; Design1
# opens at the start. In the Floating layout, then in the Docked one:
# Design2 opened in a tab of its own, four returns to the page with Home
# each left by a recent design's card, then New Design on the page and
# Ctrl+N there: each leaves the page and shows the proposed name Design3 in
# an editor in sight in the Projects panel; Esc makes nothing, a typed name
# makes Bracket.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-start-page-new-design-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-start-page-new-design'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

# The Projects panel shown at the start, as for a user who turned it on
# (mitcad#1020: hidden until then); a design opens in a tab of its own (the
# default).
Ui-Init $App $Out $QtBin @{ 'projects/panel' = 'true'; 'projects/panelTopBar' = 'true' } -StepPause 0

$git = Get-Command git -ErrorAction SilentlyContinue
if (-not $git) { Ui-Fail 'git is required: the project keeps versions' }
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
# git's configuration of the test's own: the versions' author.
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig "[user]`n`tname = Windows Tester`n`temail = windows@example.invalid`n[init]`n`tdefaultBranch = main`n"
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
foreach ($name in 'EMAIL', 'GIT_AUTHOR_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_NAME', 'GIT_COMMITTER_EMAIL', 'MITCAD_GIT') {
  Remove-Item "env:$name" -ErrorAction SilentlyContinue
}
$author = 'Windows Tester <windows@example.invalid>'

function Invoke-Cli([string[]]$Arguments) {
  $output = Ui-Run $Cli @Arguments
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli $($Arguments -join ' '): $($output -join ' / ')" }
}

$design = Join-Path $work 'block.json'
Set-Content -Encoding ascii $design @'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 10, "width": 20, "height": 5, "operation": "new_body"}}
]
'@
$env:MITCAD_TEST_STEP_MS = '100'

# One start of MitCad with the driver script, which ends it, on a project
# Shop of the layout's own (the Docked run gets no Bracket of the Floating
# one).
function Run-Layout([string]$Chrome) {
  $projects = Join-Path $work "$Chrome\projects"
  $shop = Join-Path $projects 'Shop'
  New-Item -ItemType Directory -Force $shop | Out-Null
  foreach ($name in 'Design1', 'Design2') {
    Invoke-Cli @('run', $design, '--save', (Join-Path $shop "$name.mitcad"))
  }
  Invoke-Cli @('project', 'create', $shop, '--author', $author)
  Write-Host "ok   the project for $Chrome is made"
  $env:MITCAD_PROJECTS_DIR = $projects
  # Forward slashes, as the app writes paths.
  $env:MITCAD_TEST_SHOP = $shop.Replace('\', '/')
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/start-page-new-design.mitcad-ui'
  $name = "start-page-new-design-$Chrome"
  Ui-StartApp $name @('--ui=qt', '--no-mcp', "--chrome=$Chrome", '--open', (Join-Path $shop 'Design1.mitcad'))
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "${name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${name}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${name}: the steps"
  Ui-ExpectLog 'Start page left by New Design in a project' "${name}: New Design left the page"
  if (-not (Test-Path (Join-Path $shop 'Bracket.mitcad'))) { Ui-Fail "${name}: Bracket.mitcad is not in the project" }
  if (Test-Path (Join-Path $shop 'Design3.mitcad')) { Ui-Fail "${name}: Esc made Design3.mitcad" }
  Write-Host "ok   ${Chrome}: New Design and Ctrl+N left the page, Bracket made"
}

Write-Host '--- 1. Floating: returns to the Start page, then New Design and Ctrl+N there'
Run-Layout 'floating'
Write-Host '--- 2. Docked: the same'
Run-Layout 'docked'

Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_PROJECTS_DIR -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows Start page New Design after returns in a project'
