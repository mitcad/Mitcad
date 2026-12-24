# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowSendToService.cpp app/files/ManufacturingServices.cpp app/framework/ShowFile.cpp core/model-api/src/quote_package.rs core/zip tools/cli
# check-all sources: tools/ui-scripts/send-to-service.mitcad-ui tools/ui-scripts/send-to-service.json
# Send to a manufacturing service (mitcad#2043) in the build VM, as
# tools/ui-send-to-service-test.sh on Linux: the shared steps
# tools/ui-scripts/send-to-service.mitcad-ui on the design that mitcad-cli
# makes, then the Zips as the service gets them.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-send-to-service-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-send-to-service'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$sheet = Join-Path $work 'vise - Tray - JLCCNC.zip'
$solids = Join-Path $work 'vise - JLCCNC.zip'
$skin = Join-Path $work 'vise - Skin - JLCCNC.zip'
# An earlier run's files: the save dialog would ask about them.
Remove-Item -LiteralPath $sheet, $solids, $skin -ErrorAction SilentlyContinue
$design = Join-Path $work 'vise.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/send-to-service.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_LOG_URLS = '1'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/send-to-service.mitcad-ui'
Ui-StartApp 'send-to-service' @('--ui=qt', '--no-native-dialogs', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'Send to a manufacturing service timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "Send to a manufacturing service failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'Send to a manufacturing service (mitcad#2043): every step of the script'

Add-Type -AssemblyName System.IO.Compression.FileSystem
# The files of a Zip by their names, in its order.
function Read-Zip([string]$path) {
  $files = [ordered]@{}
  $zip = [IO.Compression.ZipFile]::OpenRead($path)
  try {
    foreach ($entry in $zip.Entries) {
      $reader = New-Object IO.StreamReader($entry.Open())
      try { $files[$entry.FullName] = $reader.ReadToEnd() } finally { $reader.Dispose() }
    }
  } finally {
    $zip.Dispose()
  }
  $files
}
$tray = Read-Zip $sheet
if (($tray.Keys -join '|') -cne 'Tray.step|Tray.dxf') { Ui-Fail "the sheet's Zip has: $($tray.Keys -join ', ')" }
if ($tray['Tray.dxf'] -notmatch 'CUT_OUTER') { Ui-Fail "Tray.dxf: the Flat Pattern's outline" }
$both = Read-Zip $solids
if (($both.Keys -join '|') -cne 'Jaw.step|Guide.step|Jaw.pdf') { Ui-Fail "the solids' Zip has: $($both.Keys -join ', ')" }
foreach ($name in 'Jaw.step', 'Guide.step') {
  if ($both[$name] -notmatch 'SI_UNIT *\( *\.MILLI\. *, *\.METRE\. *\)') { Ui-Fail "${name}: STEP in millimetres" }
  if ($both[$name] -notmatch 'MANIFOLD_SOLID_BREP') { Ui-Fail "${name}: a solid" }
}
if (-not $both['Jaw.pdf'].StartsWith('%PDF-')) { Ui-Fail 'Jaw.pdf: a PDF' }
if (Test-Path -LiteralPath $skin) { Ui-Fail 'the refused surface left a Zip' }
Ui-StopApp
Write-Host 'PASS: Send to a manufacturing service (mitcad#2043)'
