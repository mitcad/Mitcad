# SPDX-License-Identifier: MIT
# check-all sources: app/projects app/files/MainWindowProjects.cpp app/MainWindowStart.cpp app/WindowManager.cpp tools/cli tools/ui-scripts/projects-open.mitcad-ui tools/ui-scripts/panel-message-top.json
# The Projects panel lists the open projects only (mitcad#2469) in the build
# VM, as tools/ui-projects-open-test.sh on Linux: the shared driver script
# tools/ui-scripts/projects-open.mitcad-ui on two projects, a project in the
# projects folder and a loose design that mitcad-cli makes: two projects
# open in two tabs both listed in the order opened, a loose design adds
# nothing, the projects folder's project is not listed, the last design of a
# project closed and it leaves, and with none open the panel says so.
#
# The test's folders are under the system's temporary folder, outside any git
# checkout (mitcad#1574).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-projects-open-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-projects-open'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{} -StepPause 0

$work = Join-Path $env:TEMP ('mitcad-ui-projects-open-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
# git's configuration of the test's own: the projects' author.
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig "[user]`n`tname = Windows Tester`n`temail = windows@example.invalid`n[init]`n`tdefaultBranch = main`n"
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
foreach ($name in 'EMAIL', 'GIT_AUTHOR_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_NAME', 'GIT_COMMITTER_EMAIL', 'MITCAD_GIT') {
  Remove-Item "env:$name" -ErrorAction SilentlyContinue
}
$env:MITCAD_PROJECTS_DIR = Join-Path $work 'projects'
New-Item -ItemType Directory -Force $env:MITCAD_PROJECTS_DIR | Out-Null

Write-Host '--- Two projects, a project in the projects folder, a loose design'
foreach ($folder in @((Join-Path $work 'Alpha'), (Join-Path $work 'Beta'), (Join-Path $env:MITCAD_PROJECTS_DIR 'Shelf'))) {
  & $Cli project create $folder --author 'Windows Tester <windows@example.invalid>' --design base.mitcad
  if ($LASTEXITCODE -ne 0) { Ui-Fail "the project $folder was not made" }
}
$loose = Join-Path $work 'loose.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/panel-message-top.json') --save $loose
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the loose design was not made' }
Write-Host 'ok   Alpha, Beta, Shelf and loose.mitcad are made'

# Forward slashes, as the app writes paths.
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/projects-open.mitcad-ui'
Ui-StartApp 'projects-open' @('--ui=qt', '--no-mcp', '--open', (Join-Path $work 'Alpha\base.mitcad'))
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'the driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the steps'
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_PROJECTS_DIR -ErrorAction SilentlyContinue
Write-Host 'ok   the panel lists the open projects only'

Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows projects open test'
