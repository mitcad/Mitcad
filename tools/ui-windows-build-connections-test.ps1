# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildCommands.cpp app/build/Connections.cpp app/library/PartPicker.cpp app/framework/TestDriver.cpp core/model-build tools/cli tools/ui-scripts/build-connections.mitcad-ui tools/ui-scripts/build-connections.json tools/ui-scripts/build-connections-library.json
# Profiles joined as they are placed, and joined another way afterwards
# (mitcad#7472) in the build VM, as tools/ui-build-connections-test.sh on
# Linux: the shared steps tools/ui-scripts/build-connections.mitcad-ui, with
# a library of a synthetic profile with a core bore, a screw, a plate and
# two connections, made here by mitcad-cli and fetched from a local git
# repository: a crossbar placed between two posts with a connection at both
# ends, changed at both junctions in Connector, and the ends' codes in the
# Cut List.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-build-connections-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-build-connections'),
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

# The library: the designs and the manifest, tagged and fetched.
$scripts = Join-Path $PSScriptRoot 'ui-scripts'
$library = Join-Path $work 'test-profiles'
Run-Cli 'library init' @('library', 'init', $library, '--id', 'test-profiles', '--name', 'Test profiles', '--license', 'MIT')
foreach ($folder in @('profiles', 'connectors', 'fasteners')) {
  New-Item -ItemType Directory -Force (Join-Path $library $folder) | Out-Null
}
Run-Cli 'profile' @('run', (Join-Path $scripts 'build-connections-profile.json'), '--save',
                    (Join-Path $library 'profiles\p-cored-test.mitcad'))
Run-Cli 'screw' @('run', (Join-Path $scripts 'build-connections-screw.json'), '--save',
                  (Join-Path $library 'fasteners\screw-test.mitcad'))
Run-Cli 'plate' @('run', (Join-Path $scripts 'build-connections-plate.json'), '--save',
                  (Join-Path $library 'connectors\plate-test.mitcad'))
Copy-Item -Force (Join-Path $scripts 'build-connections-library.json') (Join-Path $library 'mitcad-library.json')
& git -C $library -c user.name=T -c user.email=t@example.invalid add -A 2>&1 | Out-Null
& git -C $library -c user.name=T -c user.email=t@example.invalid commit -q -m 'Test parts' 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the library was not committed' }
& git -C $library tag v1.0.0 2>&1 | Out-Null
Run-Cli 'library fetch' @('library', 'fetch', $library)

# The design of the two posts; the library's path escaped for JSON.
$libraryUrl = $library.Replace('\', '\\')
$designJson = Join-Path $work 'design.json'
$text = [System.IO.File]::ReadAllText((Join-Path $scripts 'build-connections.json'))
[System.IO.File]::WriteAllText($designJson, $text.Replace('LIBRARY_URL', $libraryUrl))
$design = Join-Path $work 'build-connections.mitcad'
Run-Cli 'design' @('run', $designJson, '--save', $design)

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $scripts 'build-connections.mitcad-ui'
Ui-StartApp 'build-connections' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'connections driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "connections driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Placed with 2 connection(s)' 'a crossbar placed with a connection at both ends'
Ui-ExpectLog ', at 2 junctions, in place of the one there' 'both junctions joined another way at once'
Ui-ExpectLog ', codes A M5, B M5' "the cut list has the codes of the crossbar's ends"
Ui-ExpectLog 'TestDriver: done' 'profiles joined while placing, in Connector and in the Cut List'
Ui-StopApp
Write-Host 'PASS: connections of profiles'
