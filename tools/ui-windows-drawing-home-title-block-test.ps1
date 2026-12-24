# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindowStart.cpp app/files/StartPage.cpp app/files/MainWindowProjects.cpp
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/MainWindowDrawings.cpp app/drawings/TitleBlockEditor.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/TestDriver.cpp app/tutorials/MainWindowTutorials.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-home-title-block.mitcad-ui tools/ui-scripts/drawing-title-block-sheets.json
# A drawing left while its title block is edited with changes (mitcad#6417)
# in the build VM, as tools/ui-drawing-home-title-block-test.sh on Linux: the
# shared steps tools/ui-scripts/drawing-home-title-block.mitcad-ui on the
# design that mitcad-cli makes
# (tools/ui-scripts/drawing-title-block-sheets.json), in the Floating and the
# Docked layout: every way out of the drawing asks first, Keep Editing leaves
# the editor on with the change, Discard Changes goes on; an unchanged title
# block is not asked about.
#
# The project is under the system's temporary folder, outside any git
# checkout (mitcad#1574).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drawing-home-title-block-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drawing-home-title-block'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $env:TEMP ('mitcad-ui-home-title-block-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force $work | Out-Null
# git's configuration of the test's own: the project's author.
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig "[user]`n`tname = Windows Tester`n`temail = windows@example.invalid`n[init]`n`tdefaultBranch = main`n"
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
$env:MITCAD_PROJECTS_DIR = Join-Path $work 'projects'
New-Item -ItemType Directory -Force $env:MITCAD_PROJECTS_DIR | Out-Null
$design = Join-Path $work 'sheets.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drawing-title-block-sheets.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# The project that Open Project asks for.
& $Cli project init (Join-Path $env:MITCAD_PROJECTS_DIR 'Bench') --author 'Windows Tester <windows@example.invalid>'
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the project was not made' }
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drawing-home-title-block.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '100'

# One start of MitCad with the shared steps; the app ends with them.
function Run-Layout([string]$Name) {
  Ui-StartApp "drawing-home-title-block-$Name" @('--ui=qt', '--no-mcp', "--chrome=$Name", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "${Name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${Name}: a changed title block is asked about before the drawing is left, an unchanged one is not"
}

Run-Layout 'floating'
Run-Layout 'docked'
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Ui-StopApp
Write-Host 'PASS: a title block being edited is not dropped unasked'
