# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowPlates.cpp app/files/MainWindowPrint.cpp app/print/OwnSettingsDialog.cpp
# check-all sources: app/print/NozzleAssignments.cpp app/print/NozzlePlatesDialog.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/print_nozzles.rs core/model/src/document/print_nozzles.rs
# check-all sources: core/model/src/document/print_import.rs core/model/src/print_files core/model-leaves/src/print_files core/model-api/src/print_plates.rs
# check-all sources: tools/ui-scripts/plate-nozzles tools/ui-scripts/plate-nozzles.mitcad-ui tools/cli
# Nozzle assignments per plate (mitcad#6676) on Windows, the shared input
# script tools/ui-scripts/plate-nozzles.mitcad-ui as
# tools/ui-plate-nozzles-test.sh runs it on Linux: Import from Slicer of a
# project whose plates assign nozzles differently asks for the plate; the
# assignments are changed, undone and cleared in Plate Settings; Send to
# Slicer (a fixture slicer that does nothing) writes two plates with their own.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-plate-nozzles'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null

# The project and the design, written in the folder of the relative paths.
$scripts = Join-Path $PSScriptRoot 'ui-scripts/plate-nozzles'
Copy-Item (Join-Path $scripts 'printer.json') $work
$design = Join-Path $work 'nozzles.mitcad'
Push-Location $work
try {
  & $Cli run (Join-Path $scripts 'project.json') --save (Join-Path $work 'source.mitcad')
  $project = $LASTEXITCODE
  & $Cli run (Join-Path $scripts 'design.json') --save $design
  $boxes = $LASTEXITCODE
} finally {
  Pop-Location
}
if ($project -ne 0 -or -not (Test-Path (Join-Path $work 'project.3mf'))) { Ui-Fail 'the project was not written' }
if ($boxes -ne 0) { Ui-Fail 'the design was not written' }

# The app's temporary folder of the test's own, and a slicer that does
# nothing in the settings: the 3MF stays where it was written.
$printTemp = Join-Path $script:UiOut 'tmp'
Remove-Item -Recurse -Force $printTemp -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $printTemp | Out-Null
$env:TMP = $printTemp
$env:TEMP = $printTemp
$cmd = (Join-Path $env:SystemRoot 'System32\cmd.exe') -replace '\\', '/'
Add-Content -Encoding ascii (Join-Path $script:UiSettings 'Mitcad\Mitcad.ini') @(
  '[print]', 'slicerName=Fixture slicer', "slicerProgram=$cmd", 'format=3mf', 'reuseWindow=false',
  'slicerArguments=/c, rem')

# The script types the path with forward slashes.
$env:MITCAD_TEST_WORK = $work -replace '\\', '/'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/plate-nozzles.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_COLOR_SCHEME = 'light'
Ui-StartApp 'plate-nozzles' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'nozzle assignments driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "nozzle assignments driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'nozzles imported, changed, undone, cleared and sent'

# The 3MF written: two plates, each with its own nozzles and one object.
$file = Join-Path $printTemp 'mitcad-print\nozzles\nozzles.3mf'
if (-not (Test-Path $file)) { Ui-Fail "no 3MF at $file" }
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead($file)
try {
  $entry = $zip.GetEntry('Metadata/model_settings.config')
  if ($null -eq $entry) { Ui-Fail 'the 3MF has no model_settings.config' }
  $reader = New-Object IO.StreamReader($entry.Open())
  try { $model = $reader.ReadToEnd() } finally { $reader.Dispose() }
} finally {
  $zip.Dispose()
}
$plates = [regex]::Matches($model, '(?s)<plate>(.*?)</plate>')
if ($plates.Count -ne 2) { Ui-Fail "$($plates.Count) plates in model_settings.config, not 2" }
$nozzles = @('1 2', '1 1')
$volumes = @('0 1', '0 1')
for ($i = 0; $i -lt 2; ++$i) {
  $plate = $plates[$i].Groups[1].Value
  $lines = @(
    'key="filament_map_mode" value="Manual"',
    ('key="filament_maps" value="{0}"' -f $nozzles[$i]),
    ('key="filament_volume_maps" value="{0}"' -f $volumes[$i]))
  foreach ($line in $lines) {
    if (-not $plate.Contains($line)) { Ui-Fail "plate $($i + 1) has no $line" }
  }
  if ([regex]::Matches($plate, '<model_instance>').Count -ne 1) { Ui-Fail "plate $($i + 1) has not one object" }
}
Write-Host 'ok   two plates, each with its own nozzles and its object'
foreach ($picture in @('import', 'print', 'plate')) {
  if (-not (Test-Path (Join-Path $work "plate-nozzles-$picture-light.png"))) { Ui-Fail "no picture of $picture" }
}
Ui-StopApp
Write-Host 'PASS: nozzle assignments per plate'
