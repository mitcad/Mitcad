# SPDX-License-Identifier: MIT
# check-all sources: app/files core/import core/import-replay core/ffi-imports/src/f3d_import.rs core/ffi-imports/src/f3d_references.rs
# check-all sources: core/ffi/src/jobs.rs core/model-base/src/monitor.rs core/tests/test_exchange.cpp
# Input-driven Windows UI test of an .f3z package whose design places
# components from other documents in the package (mitcad#2703), in the
# build VM (tools/ui-windows-lib.ps1 says how the input is posted):
#   File > Open (Ctrl+O) of a synthetic package (test_exchange
#   --write-f3d-package), imported with MITCAD_TEST_IMPORT_QUESTION, which
#   makes the import ask whether to keep the imported bodies at its start,
#   as a real retry asks it partway through: the question comes over the
#   progress, Enter answers Keep Imported Bodies (the default), and the
#   design opens with the bodies of both linked documents, not empty: its
#   two bodies in their components, and in the design autosave keeps of it
#   (read back with mitcad-cli info) the three placed bodies the import
#   worker's own test counts (app.import_f3d_package_worker).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-import-package-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Cli = '',
  [string]$TestExchange = '',
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-import-package'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{} -StepPause 0
if (-not $TestExchange) { $TestExchange = Join-Path (Split-Path $script:UiApp) 'test_exchange.exe' }
if (-not (Test-Path $TestExchange)) { Ui-Fail "no $TestExchange" }
if (-not $Cli) { $Cli = Join-Path (Split-Path $script:UiApp) 'mitcad-cli.exe' }
if (-not (Test-Path $Cli)) { Ui-Fail "no $Cli" }
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
& $TestExchange --write-f3d-package $work
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the test package was not written' }
$package = Join-Path $work 'Package.f3z'
if (-not (Test-Path $package)) { Ui-Fail "no $package" }

$env:MITCAD_TEST_IMPORT_QUESTION = '1'
Ui-StartApp 'import-package'
Remove-Item Env:MITCAD_TEST_IMPORT_QUESTION
Ui-Mark
Ui-Step 'open (Ctrl+O)'                  { Ui-Key 'ctrl+o' }
Ui-Step 'type the path'                  {
  Ui-FocusDialog '^Open$'
  Ui-TypePath $package
  Ui-FocusMain
}
Ui-Step 'Preserve geometry (Enter)'      {
  Ui-FocusDialog '^Import Design$'
  Ui-Key 'Return'
  Ui-FocusMain
}
Ui-ExpectNew 'Import of Package.f3z started' 'the import runs in its own process' 60
Ui-ExpectNew 'Import of Package.f3z asks: ' 'the import asks about the imported bodies' 120
Ui-Step 'keep the imported bodies (Enter)' {
  Ui-FocusDialog '^Keep the Imported Bodies\?$'
  Ui-Key 'Return'
  Ui-FocusMain
}
Ui-ExpectNew 'Import of Package.f3z answer: keep' 'the answer goes to the import'
Ui-ExpectNew 'Imported Package.f3z: 2 bodies' 'the bodies of both linked documents arrived' 120
Ui-ExpectNew 'Imported Package.f3z: components ' 'the components the import made' 10
$components = Ui-LastLineWith 'Imported Package.f3z: components '
foreach ($component in 'Packaged part (1 bodies)', 'Packaged part (1) (1 bodies)') {
  if (-not $components.Contains($component)) { Ui-Fail "expected ${component}: $components" }
}
Write-Host 'ok   the linked documents'' components hold their bodies'
Ui-ExpectNew 'Imported Package.f3z: documents referred to: ' 'the report names the documents' 10
$referred = Ui-LastLineWith 'Imported Package.f3z: documents referred to: '
$linked = ([regex]::Matches($referred, ' linked(,|$)')).Count
if ($linked -ne 2) { Ui-Fail "expected both documents linked from the package: $referred" }
Write-Host 'ok   both documents linked from the package'

# The design as the app holds it, kept by autosave at once (a long import
# is not to be lost), read back: its bodies placed at their occurrences.
Ui-ExpectNew 'Autosaved Package: ' 'autosave kept the imported design' 30
$saved = Get-ChildItem -Path $script:UiAutosave -Filter '*.mitcad' | Sort-Object LastWriteTime | Select-Object -Last 1
if (-not $saved) { Ui-Fail "no autosaved design in $($script:UiAutosave)" }
$info = & $Cli info $saved.FullName --json | Out-String
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli info could not read $($saved.FullName)" }
$placed = @((ConvertFrom-Json $info).instances).Count
if ($placed -ne 3) { Ui-Fail "expected three placed bodies in the imported design, found $placed" }
Write-Host 'ok   three placed bodies in the imported design'

Ui-Finish 'UI Windows import package test'
