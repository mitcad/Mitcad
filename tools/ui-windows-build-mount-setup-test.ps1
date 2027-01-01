# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/commands/BuildCommands.cpp app/build/BuildModel.cpp app/build/BuildParts.cpp app/build/MainWindowMountView.cpp app/view/PickFaceView.cpp app/view/PickFaceView.hpp app/view/PickFaceGlide.cpp app/framework/CommandSession.cpp app/framework/TestDriverViewCamera.cpp app/framework/Selection.cpp app/MainWindow.cpp app/framework/TestDriver.cpp core/model-build core/model-api/src/build.rs tools/cli tools/ui-scripts/build-mount-setup.mitcad-ui tools/ui-scripts/build-mount-setup.json tools/ui-scripts/build-side-middle-profile.json tools/ui-scripts/build-side-middle-library.json
# Mount Component of a component without its mount setup (mitcad#4533)
# in the build VM: the steps tools/ui-scripts/build-mount-setup.mitcad-ui,
# with the side-middle test's library of one synthetic 20x40 profile made
# here by mitcad-cli and fetched from a local git repository, and a design
# of one profile standing and a plate with four holes and no mount setup
# beside it: a click on the plate shows Mount Face, the face pick picks its
# four holes, the side pick previews four drilled M5 holes before the setup
# is made, Mount sets the plate up and mounts it with its frames hidden and
# closes the panel, one undo takes it back. The view goes to the plate's
# largest face for the mount face, and back after the pick, after Esc and
# after the user's own orbit (mitcad#7326).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-build-mount-setup-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-build-mount-setup'),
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

# The library: the profile's design and the manifest, tagged and fetched.
$library = Join-Path $work 'test-profiles'
Run-Cli 'library init' @('library', 'init', $library, '--id', 'test-profiles', '--name', 'Test profiles', '--license', 'MIT')
New-Item -ItemType Directory -Force (Join-Path $library 'profiles') | Out-Null
Run-Cli 'profile' @('run', (Join-Path $PSScriptRoot 'ui-scripts/build-side-middle-profile.json'), '--save',
                    (Join-Path $library 'profiles\p-two-slot-test.mitcad'))
Copy-Item -Force (Join-Path $PSScriptRoot 'ui-scripts/build-side-middle-library.json') (Join-Path $library 'mitcad-library.json')
& git -C $library -c user.name=T -c user.email=t@example.invalid add -A 2>&1 | Out-Null
& git -C $library -c user.name=T -c user.email=t@example.invalid commit -q -m 'Test part' 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the library was not committed' }
& git -C $library tag v1.0.0 2>&1 | Out-Null
Run-Cli 'library fetch' @('library', 'fetch', $library)

# The design: the upright and the plate; the library's path escaped for JSON.
$libraryUrl = $library.Replace('\', '\\')
$designJson = Join-Path $work 'design.json'
$text = [System.IO.File]::ReadAllText((Join-Path $PSScriptRoot 'ui-scripts/build-mount-setup.json'))
[System.IO.File]::WriteAllText($designJson, $text.Replace('LIBRARY_URL', $libraryUrl))
$design = Join-Path $work 'build-mount-setup.mitcad'
Run-Cli 'design' @('run', $designJson, '--save', $design)

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/build-mount-setup.mitcad-ui'
Ui-StartApp 'build-mount-setup' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'mount setup driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "mount setup driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'needs its mount setup' 'a plate without its mount setup asks for its setup picks'
Ui-ExpectLog 'the view for the mount face: 45.0 degrees to its face' 'the view goes to the plate for its mount face'
Ui-ExpectLog 'the view goes back to where it was' 'the view goes back after the face'
Ui-ExpectLog 'mount face picked, 4 hole(s) of its most common size' 'the face pick picks its four holes'
Ui-ExpectLog 'drill M5, drill M5, drill M5, drill M5' 'the preview lists four drilled M5 holes before the setup'
Ui-ExpectLog 'mounted, 4 hole(s), 0 hardware' 'the plate set up and mounted with its four holes'
Ui-ExpectLog 'TestDriver: done' 'a plate without its setup mounted on a profile side'
Ui-StopApp
Write-Host 'PASS: a plate without its setup mounted on a profile side'
