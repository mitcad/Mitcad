# SPDX-License-Identifier: MIT
# check-all sources: app/files/SheetRulesLibraryDialog.cpp app/files/SheetRulesForm.cpp app/commands/SheetRulesChoices.cpp app/commands/SheetRulesCopy.cpp app/commands/SheetCommands.cpp app/framework/CommandSessionName.cpp core/model/src/sheet_rules_library.rs core/model/src/document/default_names.rs core/model-api/src/default_feature_name.rs tools/cli
# Sheet rules kept in libraries (mitcad#6984) in the build VM, as
# tools/ui-sheet-rules-library-test.sh on Linux, with the shared input script
# tools/ui-scripts/sheet-rules-library.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/sheet-process.json), saved in a project folder; My
# library is the test's own folder (MITCAD_PRINT_LIBRARY_DIR). The files are
# checked afterwards.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sheet-rules-library-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sheet-rules-library'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '100'

# Read-Rules path: the one item of a rules file.
function Read-Rules([string]$Path) {
  if (-not (Test-Path $Path)) { Ui-Fail "no $Path" }
  $file = [System.IO.File]::ReadAllText($Path) | ConvertFrom-Json
  if ($file.format -ne 'mitcad-sheet-rules' -or @($file.rules).Count -ne 1) { Ui-Fail "$Path does not hold one item" }
  return $file.rules[0]
}

$work = Join-Path $script:UiOut 'work'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
$project = Join-Path $work 'project'
New-Item -ItemType Directory -Force (Join-Path $project '.mitcad') | Out-Null
[System.IO.File]::WriteAllText((Join-Path $project '.mitcad\project.json'), '{"format":"mitcad-project","version":1}')
$design = Join-Path $project 'sheet.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sheet-process.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_PRINT_LIBRARY_DIR = Join-Path $work 'print-library'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sheet-rules-library.mitcad-ui'
Ui-StartApp 'sheet-rules-library' @('--ui=qt', '--no-mcp', '--no-native-dialogs', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'the driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) { Ui-Fail "the driver failed (exit code $exitCode)" }
Ui-ExpectLog 'TestDriver: done' 'every step of the script'
Ui-StopApp

foreach ($path in @((Join-Path $work 'print-library\sheet-rules\shop-1-5.json'), (Join-Path $work 'shop-export.json'))) {
  $shop = Read-Rules $path
  if ($shop.name -ne 'Shop 1.5' -or $shop.category -ne 'Brake' -or $shop.version -ne 2 -or
      $shop.rules.thickness -ne 2 -or $shop.rules.bend_radius -ne 2 -or
      $shop.rules.allowance.type -ne 'bend_deduction' -or $shop.rules.allowance.deduction -ne 2.9) {
    Ui-Fail "$path does not hold Shop 1.5 with its values"
  }
}
$steel = Read-Rules (Join-Path $project 'print-library\sheet-rules\steel-1-mm.json')
if ($steel.name -ne 'Steel 1 mm' -or $steel.id -like 'mitcad-*') { Ui-Fail 'the copy of the built-in rule is not one of its own' }
$own = Read-Rules (Join-Path $project 'print-library\sheet-rules\shop-1-5.json')
if ($own.rules.thickness -ne 2 -or $null -ne $own.rules.origin) { Ui-Fail "This project does not have the design's rules" }
Write-Host 'PASS: Sheet Rules Library window and library rules in Face'
