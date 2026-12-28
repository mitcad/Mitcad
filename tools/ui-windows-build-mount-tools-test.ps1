# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/build/MainWindowMountView.cpp app/view/PickFaceView.cpp app/view/PickFaceView.hpp app/view/PickFaceGlide.cpp app/framework/CommandSession.cpp app/framework/TestDriverViewCamera.cpp app/browser/BrowserController.cpp app/browser/TimelineWidget.cpp app/browser/DocumentSnapshot.cpp app/browser/ReplaceComponentDialog.cpp app/files/LibraryDialogs.cpp app/MainWindow.cpp app/framework/TestDriver.cpp core/model-build core/model-api/src/build.rs tools/cli tools/ui-scripts/build-mount-tools.mitcad-ui tools/ui-scripts/build-mount-tools.json tools/ui-scripts/build-mount-tools-bracket.json tools/ui-scripts/build-side-middle-profile.json tools/ui-scripts/build-side-middle-library.json
# Mount Component's tools (mitcad#4374) in the build VM, as
# tools/ui-build-mount-tools-test.sh on Linux: the shared steps
# tools/ui-scripts/build-mount-tools.mitcad-ui, with a test library made
# here by mitcad-cli (the side-middle test's synthetic 20x40 profile and a
# bracket with its mount setup) and fetched from a local git repository:
# Source From Library... inserts the bracket and it is mounted; a mount out
# of date is marked in the Browser and the timeline and Bring the Holes
# Along fixes it; Replace Component with a plate without a mount setup
# opens Mount Setup, which replaces; the view goes to the plate for its
# mount face and back (mitcad#7326).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-build-mount-tools-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-build-mount-tools'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null

function Run-Cli([string]$What, [string[]]$Arguments) {
  $output = Ui-Run $Cli @Arguments
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli ${What}: $($output -join ' / ')" }
}

$git = Get-Command git -ErrorAction SilentlyContinue
if (-not $git) { Ui-Fail 'git is not installed: the test library cannot be fetched' }
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig ''
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
$env:MITCAD_LIBRARIES_DIR = Join-Path $work 'cache'

# The library: the profile and the bracket, tagged and fetched.
$library = Join-Path $work 'test-profiles'
Run-Cli 'library init' @('library', 'init', $library, '--id', 'test-profiles', '--name', 'Test profiles', '--license', 'MIT')
New-Item -ItemType Directory -Force (Join-Path $library 'profiles') | Out-Null
Run-Cli 'profile' @('run', (Join-Path $PSScriptRoot 'ui-scripts/build-side-middle-profile.json'), '--save',
                    (Join-Path $library 'profiles\p-two-slot-test.mitcad'))
Copy-Item -Force (Join-Path $PSScriptRoot 'ui-scripts/build-side-middle-library.json') (Join-Path $library 'mitcad-library.json')
$bracket = Join-Path $work 'bracket.mitcad'
Run-Cli 'bracket' @('run', (Join-Path $PSScriptRoot 'ui-scripts/build-mount-tools-bracket.json'), '--save', $bracket)
Run-Cli 'library add' @('library', 'add', $library, $bracket, '--id', 'bracket', '--name', 'Bracket',
                        '--designation', 'Bracket', '--category', 'brackets')
& git -C $library -c user.name=T -c user.email=t@example.invalid add -A 2>&1 | Out-Null
& git -C $library -c user.name=T -c user.email=t@example.invalid commit -q -m 'Test parts' 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the library was not committed' }
& git -C $library tag v1.0.0 2>&1 | Out-Null
Run-Cli 'library fetch' @('library', 'fetch', $library)

# The design: the upright and the plate; the library's path escaped for JSON.
$libraryUrl = $library.Replace('\', '\\')
$designJson = Join-Path $work 'design.json'
$text = [System.IO.File]::ReadAllText((Join-Path $PSScriptRoot 'ui-scripts/build-mount-tools.json'))
[System.IO.File]::WriteAllText($designJson, $text.Replace('LIBRARY_URL', $libraryUrl))
$design = Join-Path $work 'build-mount-tools.mitcad'
Run-Cli 'design' @('run', $designJson, '--save', $design)

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/build-mount-tools.mitcad-ui'
Ui-StartApp 'build-mount-tools' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(360000)) { Ui-Fail 'mount tools driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "mount tools driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Mount Component: library part bracket inserted as ' 'From Library inserts the bracket as a copy'
Ui-ExpectLog 'mounted, 4 hole(s), 0 hardware' 'the library bracket mounted with its four holes'
Ui-ExpectLog 'Browser holes out of date Root/' 'the Browser marks the mount out of date'
Ui-ExpectLog 'Timeline holes out of date: ' 'the timeline marks its points and holes'
Ui-ExpectLog 'Bring the Holes Along of ' 'Bring the Holes Along brings them along'
Ui-ExpectLog 'Command Mount Setup started' 'Replace with a plate without a setup opens Mount Setup'
Ui-ExpectLog 'set up with 4 hole(s) and replaced' 'Mount Setup sets the plate up and replaces'
Ui-ExpectLog 'TestDriver: done' 'the Source row, Bring the Holes Along and Mount Setup'
Ui-StopApp
Write-Host 'PASS: the Source row, Bring the Holes Along and Mount Setup'
