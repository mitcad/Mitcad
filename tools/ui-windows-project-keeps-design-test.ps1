# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowProjects.cpp app/MainWindowStart.cpp app/WindowManager.cpp app/cloud/MainWindowCloud.cpp app/cloud/MainWindowCloudLinks.cpp tools/cli tools/ui-scripts/project-keeps-design.mitcad-ui tools/ui-scripts/panel-message-top.json
# Making a project keeps the open design (mitcad#2461) in the build VM, as
# tools/ui-project-keeps-design-test.sh on Linux: the shared driver script
# tools/ui-scripts/project-keeps-design.mitcad-ui on a loose design that
# mitcad-cli makes: New Project makes a project that opens in a new tab, and
# the design's tab stays.
#
# The test's folders are under the system's temporary folder, outside any git
# checkout (mitcad#1574).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-project-keeps-design-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-project-keeps-design'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{} -StepPause 0

$work = Join-Path $env:TEMP ('mitcad-ui-project-keeps-design-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
# git's configuration of the test's own: the author New Project offers.
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig "[user]`n`tname = Windows Tester`n`temail = windows@example.invalid`n[init]`n`tdefaultBranch = main`n"
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
foreach ($name in 'EMAIL', 'GIT_AUTHOR_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_NAME', 'GIT_COMMITTER_EMAIL', 'MITCAD_GIT') {
  Remove-Item "env:$name" -ErrorAction SilentlyContinue
}
$env:MITCAD_PROJECTS_DIR = Join-Path $work 'projects'
New-Item -ItemType Directory -Force $env:MITCAD_PROJECTS_DIR | Out-Null

Write-Host '--- A loose design'
$design = Join-Path $work 'part.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/panel-message-top.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
Write-Host 'ok   part.mitcad is made'

# Forward slashes, as the app writes paths.
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/project-keeps-design.mitcad-ui'
Ui-StartApp 'project-keeps-design' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'the driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the steps'
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
if (-not (Test-Path (Join-Path $work 'Kept\.mitcad\project.json') -PathType Leaf)) { Ui-Fail 'no project in Kept' }
Write-Host "ok   the project is made, the design's tab kept"

Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows project keeps design test'
