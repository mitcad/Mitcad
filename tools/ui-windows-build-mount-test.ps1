# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/commands/BuildCommands.cpp app/build/BuildModel.cpp app/build/BuildParts.cpp app/library/PartPicker.cpp app/framework/Selection.cpp app/MainWindow.cpp app/framework/TestDriver.cpp core/model-build core/model-api/src/build.rs tools/cli tools/ui-scripts/build-mount.mitcad-ui tools/ui-scripts/build-mount.json tools/ui-scripts/build-side-middle-profile.json tools/ui-scripts/build-mount-library.json tools/ui-scripts/build-mount-cap-screw.json tools/ui-scripts/build-mount-slot-screw.json
# Mount Component (mitcad#4345, mitcad#4374) in the build VM, as
# tools/ui-build-mount-test.sh on Linux: the shared steps
# tools/ui-scripts/build-mount.mitcad-ui, with a library of the
# side-middle test's synthetic 20x40 profile, a cap screw and a slot screw
# made here by mitcad-cli and fetched from a local git repository, and a design of one profile standing
# and a bracket with its mount setup beside it: a click on the bracket
# hides its setup picks, a click on the profile's side previews four
# drilled M5 clearance holes, Mount puts the bracket on the side and cuts
# the holes into the profile, one undo takes it back.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-build-mount-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-build-mount'),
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

# The library: the parts' designs and the manifest, tagged and fetched.
$library = Join-Path $work 'test-profiles'
Run-Cli 'library init' @('library', 'init', $library, '--id', 'test-profiles', '--name', 'Test profiles', '--license', 'MIT')
New-Item -ItemType Directory -Force (Join-Path $library 'profiles') | Out-Null
New-Item -ItemType Directory -Force (Join-Path $library 'fasteners') | Out-Null
Run-Cli 'profile' @('run', (Join-Path $PSScriptRoot 'ui-scripts/build-side-middle-profile.json'), '--save',
                    (Join-Path $library 'profiles\p-two-slot-test.mitcad'))
foreach ($screw in @('cap', 'slot')) {
  Run-Cli "$screw screw" @('run', (Join-Path $PSScriptRoot "ui-scripts/build-mount-$screw-screw.json"), '--save',
                           (Join-Path $library "fasteners\$screw-screw-test.mitcad"))
}
Copy-Item -Force (Join-Path $PSScriptRoot 'ui-scripts/build-mount-library.json') (Join-Path $library 'mitcad-library.json')
& git -C $library -c user.name=T -c user.email=t@example.invalid add -A 2>&1 | Out-Null
& git -C $library -c user.name=T -c user.email=t@example.invalid commit -q -m 'Test parts' 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the library was not committed' }
& git -C $library tag v1.0.0 2>&1 | Out-Null
Run-Cli 'library fetch' @('library', 'fetch', $library)

# The design: the upright and the bracket; the library's path escaped for JSON.
$libraryUrl = $library.Replace('\', '\\')
$designJson = Join-Path $work 'design.json'
$text = [System.IO.File]::ReadAllText((Join-Path $PSScriptRoot 'ui-scripts/build-mount.json'))
[System.IO.File]::WriteAllText($designJson, $text.Replace('LIBRARY_URL', $libraryUrl))
$design = Join-Path $work 'build-mount.mitcad'
Run-Cli 'design' @('run', $designJson, '--save', $design)

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/build-mount.mitcad-ui'
Ui-StartApp 'build-mount' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'mount driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "mount driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'has its mount setup' 'a bracket with its mount setup needs no setup picks'
Ui-ExpectLog 'drill M5, drill M5, drill M5, drill M5' 'the preview lists four drilled M5 clearance holes'
Ui-ExpectLog 'mounted, 4 hole(s), 0 hardware' 'the bracket mounted with its four holes'
Ui-ExpectLog 'TestDriver: done' 'a bracket mounted on a profile side'
Ui-StopApp
Write-Host 'PASS: a bracket mounted on a profile side'
