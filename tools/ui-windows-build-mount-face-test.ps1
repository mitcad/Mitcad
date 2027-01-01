# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/commands/PlaceInputs.cpp app/build/BuildModel.cpp app/build/BuildParts.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp core/model-build/src/mount.rs core/model-build/src/mount_face.rs core/model-api/src/build.rs tools/cli tools/ui-scripts/build-mount-face.mitcad-ui tools/ui-scripts/build-mount-face.json tools/ui-scripts/build-mount-face-base.json
# Mount Component on a flat face of any body (mitcad#6892) in the build VM,
# as tools/ui-build-mount-face-test.sh on Linux: the shared steps
# tools/ui-scripts/build-mount-face.mitcad-ui on a design and a linked plate
# made here by mitcad-cli: the edges, the middle and the holes that are
# there, a hole past the edge that turns Mount off, an edit and Undo, Holes
# In and a linked plate machined in the assembly.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-build-mount-face-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-build-mount-face'),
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

# The linked plate, then the design; the file's path escaped for JSON.
$base = Join-Path $work 'base.mitcad'
Run-Cli 'linked plate' @('run', (Join-Path $PSScriptRoot 'ui-scripts/build-mount-face-base.json'), '--save', $base)
$designJson = Join-Path $work 'design.json'
$text = [System.IO.File]::ReadAllText((Join-Path $PSScriptRoot 'ui-scripts/build-mount-face.json'))
[System.IO.File]::WriteAllText($designJson, $text.Replace('BASE_FILE', $base.Replace('\', '\\')))
$design = Join-Path $work 'build-mount-face.mitcad'
Run-Cli 'design' @('run', $designJson, '--save', $design)

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/build-mount-face.mitcad-ui'
Ui-StartApp 'build-mount-face' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'mount on a face driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "mount on a face driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'on a flat face, measured from edges' 'a click on a face is measured from its edges'
Ui-ExpectLog 'on a flat face, measured from middle' 'the middle of the face snapped to'
Ui-ExpectLog 'on a flat face, measured from existing' 'the holes that are there snapped to'
Ui-ExpectLog 'mounted, 4 hole(s), 0 hardware' 'the bracket mounted with its four holes'
Ui-ExpectLog 'TestDriver: done' 'Mount Component on a flat face'
Ui-StopApp
Write-Host 'PASS: Mount Component on a flat face'
