# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/view/ViewController.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: tools/ui-scripts/drafting-background.mitcad-ui tools/ui-scripts/drafting-background.json
# The backgrounds of 2D drafting (mitcad#5227) in the build VM: the steps
# tools/ui-scripts/drafting-background.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-background.json: Drawing1
# with a line in its model space), on the Light theme: the line in black on
# the theme's background; Model space background #202020 and Sheet paper
# #fff0c0 chosen in Preferences > Display, the line's ink white along it
# and the chosen background beside it, the sheet's paper in its color;
# both back to their defaults, the line in black again; the Theme changed
# to Dark and back with the sheet shown, the area round its paper following
# (mitcad#6869).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-background-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-background'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-background.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-background.mitcad-ui'
$env:MITCAD_TEST_PREFERENCES_DONE = 'Return' # OK of the Preferences dialog
# The Theme Light, not a scheme a test variable would force: a dark model
# space background chosen on a light theme. One [appearance] group
# (mitcad#2196).
Remove-Item Env:MITCAD_TEST_COLOR_SCHEME -ErrorAction SilentlyContinue
$ini = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
$baseIni = @(Get-Content $ini -ErrorAction SilentlyContinue)
Set-Content -Encoding ascii $ini ($baseIni + @('[appearance]', 'theme=light'))
Ui-StartApp 'drafting-background' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail 'drafting background driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting background driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drafting background #202020 (chosen), ink #ffffff' 'the dark model space background drawn, the ink white'
Ui-ExpectLog 'Drawing sheet backgrounds: paper #fff0c0' 'the paper in the chosen color'
Ui-ExpectLog 'Preferences: drafting backgrounds model theme, paper white, workspace theme' 'the defaults again'
Ui-ExpectLog 'Drawing sheet painted (theme): ' 'the sheet painted again when the theme changed'
Ui-ExpectLog 'TestDriver: done' 'the drafting areas followed the backgrounds'
Ui-StopApp
Write-Host 'PASS: drafting background'
