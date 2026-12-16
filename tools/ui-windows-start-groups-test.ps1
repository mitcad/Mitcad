# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartGroups.cpp app/files/StartAddCard.cpp app/files/StartBrowser.cpp
# check-all sources: app/cloud core/cloud core/ffi/src/cloud.rs tools/cli app/MainWindowStart.cpp app/projects/ProjectsTree.cpp
# The Start page's projects grouped by where they live (mitcad#2336) in the
# build VM, as tools/ui-start-groups-test.sh on Linux: the shared steps
# tools/ui-scripts/start-groups.mitcad-ui against the stand-in for the
# service that mitcad-cli serves (cloud test-server --scenario groups), with
# fresh preferences (MitCad Cloud off), curl.exe as the browser of the
# sign-in and two projects in the projects folder, Shop (local) and Team
# (its versions also in a git remote, a bare repository standing in for
# it): the Projects group alone while off, Team's git-remote icon; My public
# projects once on; a free account's menu; a folder made and renamed in
# place, a project dragged into it and moved back by Undo; the folder
# deleted and restored by Undo (mitcad#2386); New Public Project... from its
# add row; the Projects group folded and unfolded.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-start-groups-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-start-groups'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
# A fresh folder each run: a rerun after a failure finds Team made already.
if (Test-Path $work) { Remove-Item -Recurse -Force $work }
New-Item -ItemType Directory -Force $work | Out-Null

# The two projects (as tools\ui-windows-start-page-test.ps1 makes them).
$git = Get-Command git -ErrorAction SilentlyContinue
if (-not $git) { Ui-Fail 'git is required: Team needs a git remote' }
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig "[user]`n`tname = Windows Tester`n`temail = windows@example.invalid`n[init]`n`tdefaultBranch = main`n"
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
foreach ($name in 'EMAIL', 'GIT_AUTHOR_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_NAME', 'GIT_COMMITTER_EMAIL') {
  Remove-Item "env:$name" -ErrorAction SilentlyContinue
}
$author = 'Windows Tester <windows@example.invalid>'
$projects = Join-Path $work 'projects'
New-Item -ItemType Directory -Force $projects | Out-Null
$env:MITCAD_PROJECTS_DIR = $projects
$shop = Join-Path $projects 'Shop'
$team = Join-Path $projects 'Team'
$design = Join-Path $PSScriptRoot 'ui-scripts/start-page.json'
function Invoke-Cli([string[]]$Arguments) {
  $output = & $Cli @Arguments 2>&1
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli $($Arguments -join ' '): $($output -join ' / ')" }
}
Invoke-Cli @('project', 'init', $shop, '--author', $author)
Invoke-Cli @('run', $design, '--save', (Join-Path $shop 'plate.mitcad'))
Invoke-Cli @('version', 'save', (Join-Path $shop 'plate.mitcad'), '-m', 'Add the plate', '--author', $author)
$bare = Join-Path $work 'remotes\team.git'
New-Item -ItemType Directory -Force (Split-Path $bare) | Out-Null
& $git.Source init -q --bare $bare
if ($LASTEXITCODE -ne 0) { Ui-Fail "git init --bare $bare" }
Invoke-Cli @('project', 'create', $team, '--author', $author, '--url', $bare)
Invoke-Cli @('run', $design, '--save', (Join-Path $team 'bolt.mitcad'))
Invoke-Cli @('version', 'save', (Join-Path $team 'bolt.mitcad'), '-m', 'Add the bolt', '--author', $author)
# Team's display name, written as the file it is kept in (Windows
# PowerShell drops the quotes of a JSON argument to a program).
$local = Join-Path $team '.mitcad\local'
New-Item -ItemType Directory -Force $local | Out-Null
Set-Content -Encoding ascii (Join-Path $local 'name.json') '{"name": "Team"}'
Write-Host 'ok   the projects are made'

$addressFile = Join-Path $work 'address'
Remove-Item -Force -ErrorAction SilentlyContinue $addressFile
$server = Start-Process -FilePath $Cli -ArgumentList @('cloud', 'test-server', '--address-file', "`"$addressFile`"", '--scenario', 'groups') `
  -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $work 'server.log')
try {
  for ($i = 0; $i -lt 100 -and -not (Test-Path $addressFile); $i++) { Start-Sleep -Milliseconds 100 }
  if (-not (Test-Path $addressFile)) { Ui-Fail 'the stand-in service did not start' }
  $env:MITCAD_CLOUD_SERVICE = (Get-Content -Raw $addressFile).Trim()
  $env:MITCAD_START_PAGE = '1'
  $env:MITCAD_TEST_KEYCHAIN = 'off'
  # The preference decides (off with fresh preferences), not the test hook.
  Remove-Item Env:MITCAD_TEST_CLOUD_ENABLED -ErrorAction SilentlyContinue
  $env:MITCAD_CLOUD_AVAILABLE = '1' # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)
  $env:MITCAD_TEST_CLOUD_BROWSER = 'curl.exe -s -L -o NUL'
  $env:MITCAD_TEST_LOG_URLS = '1'
  $env:MITCAD_TEST_STEP_MS = '100'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/start-groups.mitcad-ui'
  Ui-StartApp 'start-groups' @('--ui=qt', '--no-mcp')
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the shared groups steps timed out' }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the shared groups steps failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Start page project text Team: git-remote, Versions also in a git remote' 'the git project: its own icon and words'
  Ui-ExpectLog 'Start page group public: Archive/ | Workshop/ | Lamp shade | Terrace' 'My public projects once MitCad Cloud is on'
  Ui-ExpectLog 'Cloud spaces: folder made Garden in My public projects' 'a folder made'
  Ui-ExpectLog 'Cloud spaces: renamed Garden to Garden shed' 'renamed in place'
  Ui-ExpectLog 'Cloud spaces: moved Lamp shade to Garden shed' 'a project dragged into it'
  Ui-ExpectLog 'Cloud spaces: undone: Moved Lamp shade back.' 'moved back by Undo'
  Ui-ExpectLog 'Cloud spaces: deleted Garden shed' 'the folder deleted'
  Ui-ExpectLog 'Cloud spaces: undone: Restored Garden shed.' 'restored by Undo'
  Ui-ExpectLog 'Cloud spaces: made project Bird feeder in My public projects' 'New Public Project from its add row'
  Ui-ExpectLog 'TestDriver: done' 'the shared groups steps'
  Ui-StopApp
} finally {
  if ($server -and -not $server.HasExited) { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue }
}
Write-Host 'PASS: the Start page''s project groups'
