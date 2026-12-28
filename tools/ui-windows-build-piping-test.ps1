# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildPipingCommand.cpp app/cloud/PipingLibraries.cpp app/framework/CommandSession.cpp app/framework/NamedIconTile.cpp app/MainWindow.cpp app/framework/TestDriver.cpp core/model-build tools/cli tools/ui-scripts/build-piping.mitcad-ui tools/ui-scripts/build-piping.json tools/ui-scripts/piping
# Piping (mitcad#7161) in the build VM, as tools/ui-build-piping-test.sh on
# Linux: the shared steps tools/ui-scripts/build-piping.mitcad-ui, with the
# test library of tools/ui-scripts/piping made here by mitcad-cli and fetched
# from a local git repository: the group shown once a subscribers' library is
# on the computer, the choices narrowing, a line by clicked ends, a pipe to
# an end, a flange set with a weld seam, an edit and Undo.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-build-piping-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-build-piping'),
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

# The library: its designs, its index and the manifest with the licence of a
# library for subscribers, tagged; and the design that uses it, made with a
# library cache of its own.
$steps = Join-Path $PSScriptRoot 'ui-scripts/piping'
$library = Join-Path $work 'test-piping'
New-Item -ItemType Directory -Force (Join-Path $library 'parts') | Out-Null
foreach ($file in Get-ChildItem -Path $steps -Filter '*.json') {
  if ($file.BaseName -eq 'mitcad-library') { continue }
  Run-Cli $file.BaseName @('run', $file.FullName, '--save', (Join-Path $library "parts\$($file.BaseName).mitcad"))
}
$manifest = [System.IO.File]::ReadAllText((Join-Path $steps 'mitcad-library.json'))
[System.IO.File]::WriteAllText((Join-Path $library 'mitcad-library.json'),
  $manifest.Replace('"license": "MIT"', '"license": "LicenseRef-MitCad-Part-Library-1.0"'))
Run-Cli 'library index' @('library', 'index', $library)
& git -C $library init -q 2>&1 | Out-Null
& git -C $library -c user.name=T -c user.email=t@example.invalid add -A 2>&1 | Out-Null
& git -C $library -c user.name=T -c user.email=t@example.invalid commit -q -m 'Test piping' 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the library was not committed' }
& git -C $library tag v1.0.0 2>&1 | Out-Null
$env:MITCAD_LIBRARIES_DIR = Join-Path $work 'cli-cache'
Run-Cli 'library fetch' @('library', 'fetch', $library)
$design = Join-Path $work 'build-piping.mitcad'
Run-Cli 'design' @('run', (Join-Path $PSScriptRoot 'ui-scripts/build-piping.json'), '--save', $design)

# The application's own library cache: empty.
$env:MITCAD_LIBRARIES_DIR = Join-Path $work 'cache'
$env:MITCAD_TEST_FINE = 'ctrl'
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/build-piping.mitcad-ui'
Ui-StartApp 'build-piping' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'the piping driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the piping driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Piping: shown' 'the group comes with the library'
Ui-ExpectLog '0 library design(s) read' "the panel opens without a library's design"
Ui-ExpectLog 'length 568.000 to an end' 'a pipe as long as it is to the end picked'
Ui-ExpectLog 'Piping flange set: gasket, flange, bolt' 'a flange with what goes with it'
Ui-ExpectLog 'TestDriver: done' 'a line of pipes, a flange set, an edit and Undo'
Ui-StopApp
Write-Host 'PASS: piping'
