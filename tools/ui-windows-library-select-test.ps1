# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/Libraries.cpp app/library/PartPicker.cpp
# check-all sources: app/library/SelectedDetails.cpp app/library/TilePictures.cpp app/framework/BackgroundCheck.hpp
# check-all sources: app/commands/MountCommands.cpp app/library/PlacingOptions.cpp core/vcs/src/library tools/cli
# check-all sources: tools/ui-scripts/library-select.mitcad-ui tools/ui-scripts/library-select.py
# The component selected in Insert from Library, read by itself after the
# tiles (mitcad#7269), in the build VM: the driver script of the Linux test
# (tools/ui-library-select-test.sh) on the same library, and the same check
# of the log. git is needed: the library is fetched from a local repository.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-library-select-test.ps1 [-App build\dev\mitcad.exe] [-Cli build\dev\tools\cli\mitcad-cli.exe] [-Python python.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Cli = '',
  [string]$Python = '',
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-library-select'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}

$git = Get-Command git -ErrorAction SilentlyContinue
if (-not $git) { Ui-Fail 'git is not installed: the library cannot be fetched' }
if (-not $Cli) {
  $Cli = @('mitcad-cli.exe', '..\tools\cli\mitcad-cli.exe', 'tools\cli\mitcad-cli.exe') |
    ForEach-Object { Join-Path (Split-Path $script:UiApp) $_ } | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $Cli) { Ui-Fail "no mitcad-cli.exe beside $($script:UiApp); pass -Cli" }
if (-not $Python) {
  $found = Get-Command python -ErrorAction SilentlyContinue
  if ($found) { $Python = $found.Source }
}
if (-not $Python) { Ui-Fail 'no Python to make the library; pass -Python' }
# A folder of this run's own: an earlier run's library is not used again.
$work = Join-Path $script:UiOut ('files-' + (Get-Date -Format 'yyyyMMdd-HHmmss-fff'))
New-Item -ItemType Directory -Force $work | Out-Null
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig ''
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
$env:PYTHONDONTWRITEBYTECODE = '1'
$env:MITCAD_LIBRARIES_DIR = Join-Path $work 'cache'
$many = Join-Path $PSScriptRoot 'ui-scripts/library-select.py'

# Run-Python WHAT ARGUMENTS: the script, its output shown when it fails (its
# standard error is no PowerShell error).
function Run-Python([string]$What, [string[]]$Arguments) {
  $ErrorActionPreference = 'Continue'
  $output = & $Python -I $many @Arguments 2>&1 | ForEach-Object { "$_" }
  $status = $LASTEXITCODE
  $ErrorActionPreference = 'Stop'
  if ($status -ne 0) { Ui-Fail "${What}: $($output -join ' / ')" }
  $output | Write-Host
}
Run-Python 'the library of 48 components was not made' @('make', $Cli, $work, $env:MITCAD_LIBRARIES_DIR)

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/library-select.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '70'
Ui-StartApp 'library-select' @('--ui=qt', '--no-mcp', '--no-native-dialogs', '--open', (Join-Path $work 'empty.mitcad'))
# The handle read while the app runs: without it ExitCode stays empty after
# the exit (Start-Process -PassThru), which read as a failure on Windows.
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the library selection driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the library selection driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'every step of the selection passed'
$log = $script:UiLog
Ui-StopApp
Run-Python 'what was read, and when, is not right' @('check', $log)
Write-Host 'PASS: Insert from Library: the component selected'
