# SPDX-License-Identifier: MIT
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineHistoryList.cpp app/browser/MountCard.cpp app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp app/MainWindow.cpp app/commands/BuildMountCommand.cpp core/model-build/src/mount_dissolve.rs core/model-build/src/mount_cell.rs core/model-api/src/build.rs tools/cli tools/ui-scripts/timeline-mount-cell.mitcad-ui tools/ui-scripts/build-mount.json tools/ui-scripts/build-side-middle-profile.json tools/ui-scripts/build-side-middle-library.json
# A Build mount's timeline cell (mitcad#4578) in the build VM: the shared
# steps tools/ui-scripts/timeline-mount-cell.mitcad-ui on the Mount
# Component test's design and library (as ui-windows-build-mount-test.ps1):
# the bracket mounted, its one timeline cell, a click on it editing the
# mount, the list of what it contains over the cell, a row's warning,
# the mount dissolved before its joint is edited on its own, Cancel and
# Undo bringing the mount back.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-timeline-mount-cell-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-timeline-mount-cell'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null

function Run-Cli([string]$What, [string[]]$Arguments) {
  $output = & $Cli @Arguments 2>&1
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

# The design: the upright and the bracket; the library's path escaped for JSON.
$libraryUrl = $library.Replace('\', '\\')
$designJson = Join-Path $work 'design.json'
$text = [System.IO.File]::ReadAllText((Join-Path $PSScriptRoot 'ui-scripts/build-mount.json'))
[System.IO.File]::WriteAllText($designJson, $text.Replace('LIBRARY_URL', $libraryUrl))
$design = Join-Path $work 'build-mount.mitcad'
Run-Cli 'design' @('run', $designJson, '--save', $design)

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/timeline-mount-cell.mitcad-ui'
Ui-StartApp 'timeline-mount-cell' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'timeline mount cell driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "timeline mount cell driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'mounted, 4 hole(s), 0 hardware' 'the bracket mounted with its four holes'
Ui-ExpectLog 'Timeline mount Bracket clicked: edit the mount' 'a click on the mount cell edits the mount'
Ui-ExpectLog 'Mount list shown for Mount Bracket' 'the list of what the mount contains over its cell'
Ui-ExpectLog 'cancelled: the mount of Bracket is back' 'Cancel in the item panel takes the dissolve back'
Ui-ExpectLog 'TestDriver: done' 'a mount shown as one timeline cell'
Ui-StopApp
Write-Host 'PASS: a mount shown as one timeline cell'
