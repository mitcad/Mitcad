# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowJoints.cpp app/OcctViewer.cpp app/projects app/files/MainWindowFiles.cpp
# check-all sources: app/files/MainWindowArrivals.cpp app/framework/TestDriver.cpp
# check-all sources: app/framework/TestDriverOrbitCenter.cpp app/framework/TestDriverPointer.cpp
# check-all sources: core/model/src/document/assembly_poses.rs core/model-api/src/components.rs tools/cli
# check-all sources: tools/ui-scripts/active-component-drag.mitcad-ui
# Designs dropped from the Projects panel into a new design's active
# Component1 drag one by one (mitcad#6692) in the build VM, as
# tools/ui-active-component-drag-test.sh on Linux: the shared input script
# tools/ui-scripts/active-component-drag.mitcad-ui on the Local project Box
# that mitcad-cli makes here (three blocks and the open design).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-active-component-drag-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-active-component-drag'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

# The Projects panel shown at the start, as for a user who turned it on.
Ui-Init $App $Out $QtBin @{ 'projects/panel' = 'true'; 'projects/panelTopBar' = 'true' }

$git = Get-Command git -ErrorAction SilentlyContinue
if (-not $git) { Ui-Fail 'git is required: the project is a git repository' }
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
# git's configuration of the test's own: the versions' author.
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig "[user]`n`tname = Windows Tester`n`temail = windows@example.invalid`n[init]`n`tdefaultBranch = main`n"
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
foreach ($name in 'EMAIL', 'GIT_AUTHOR_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_NAME', 'GIT_COMMITTER_EMAIL') {
  Remove-Item "env:$name" -ErrorAction SilentlyContinue
}
$projects = Join-Path $work 'projects'
$env:MITCAD_PROJECTS_DIR = $projects
$project = Join-Path $projects 'Box'
New-Item -ItemType Directory -Force $project | Out-Null

function Invoke-Cli([string[]]$Arguments) {
  $output = Ui-Run $Cli @Arguments
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli $($Arguments -join ' '): $($output -join ' / ')" }
}

$scripts = Join-Path $PSScriptRoot 'ui-scripts'
$open = Join-Path $project 'open.mitcad'
Invoke-Cli @('run', (Join-Path $scripts 'insert-component-wait-open.json'), '--save', $open)
foreach ($design in 'bracket', 'clip', 'washer') {
  Invoke-Cli @('run', (Join-Path $scripts 'project-design-drop-part.json'), '--save',
               (Join-Path $project "$design.mitcad"))
}
Invoke-Cli @('project', 'create', $project, '--author', 'Windows Tester <windows@example.invalid>')
Write-Host 'ok   the project Box is made'

$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $scripts 'active-component-drag.mitcad-ui'
Ui-StartApp 'active-component-drag' @('--ui=qt', '--no-mcp', '--no-recovery', '--chrome=floating', '--open', $open)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the active component drag driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the active component drag driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the dropped designs drag one by one, a drop says how many it takes'
Ui-StopApp

Write-Host 'PASS: Components inside the active component drag one by one'
