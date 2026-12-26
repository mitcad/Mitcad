# SPDX-License-Identifier: MIT
# check-all sources: app/files/ThreadLibraryDialog.cpp app/commands/HoleCommands.cpp core/model-leaves/src/thread_library.rs tools/cli
# Thread sizes of one's own (mitcad#4520, its tests mitcad#4647) in the
# build VM, as tools/ui-thread-library-test.sh on Linux, on the design that
# mitcad-cli makes (tools/ui-scripts/thread-library.json), saved in a
# project folder; My library is the test's own folder
# (MITCAD_PRINT_LIBRARY_DIR):
#   1. tools/ui-scripts/thread-library-window.mitcad-ui: the Thread Library
#      window's New List, New Size, Duplicate, Edit, Copy to Other Place,
#      Export List... and Import List... (with Qt's own file dialogs,
#      --no-native-dialogs, as on Linux) and Delete; the files checked
#      afterwards.
#   2. tools/ui-scripts/thread-library-panels.mitcad-ui in the Floating and
#      the Docked layout: the library's sizes in the Thread and Hole panels,
#      the suggestion for a picked face built-in, the detach shown, Save as
#      Size... into This project's list Bench (checked afterwards).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-thread-library-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-thread-library'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '100'

# New-Design folder: the design saved in the project folder <folder>\project.
function New-Design([string]$Folder) {
  $project = Join-Path $Folder 'project'
  New-Item -ItemType Directory -Force (Join-Path $project '.mitcad') | Out-Null
  [System.IO.File]::WriteAllText((Join-Path $project '.mitcad\project.json'), '{"format":"mitcad-project","version":1}')
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/thread-library.json') --save (Join-Path $project 'thread-library.mitcad')
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
}

# Invoke-Script name script arguments: MitCad driven by the input script to
# its end on the folder's design.
function Invoke-Script([string]$Name, [string]$Script, [string[]]$Arguments) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Script"
  $design = Join-Path $env:MITCAD_TEST_WORK 'project\thread-library.mitcad'
  Ui-StartApp $Name (@('--ui=qt', '--no-mcp', '--no-native-dialogs') + $Arguments + @('--open', $design))
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "${Name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: the driver failed (exit code $exitCode)"
  }
}

# Read-List path: a list file's JSON.
function Read-List([string]$Path) {
  if (-not (Test-Path $Path)) { Ui-Fail "no $Path" }
  return [System.IO.File]::ReadAllText($Path) | ConvertFrom-Json
}

# 1. The window.
$work = Join-Path $script:UiOut 'window'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
New-Design $work
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_PRINT_LIBRARY_DIR = Join-Path $work 'print-library'
Invoke-Script 'thread-library-window' 'thread-library-window.mitcad-ui' @()
Ui-ExpectLog 'TestDriver: done' 'window: lists and sizes made, copied, exported, imported and deleted'
Ui-StopApp
$user = Read-List (Join-Path $work 'print-library\threads\shop.json')
if (@($user.sizes).Count -ne 1 -or $user.sizes[0].designation -ne 'M61x1 shop' -or $user.sizes[0].version -ne 2) {
  Ui-Fail "window: My library's Shop is not M61x1 shop, version 2"
}
$project = Read-List (Join-Path $work 'project\print-library\threads\shop.json')
if (@($project.sizes).Count -ne 1 -or $project.sizes[0].designation -ne 'M61x1 shop' -or
    $project.sizes[0].version -ne 3 -or $project.sizes[0].id -ne $user.sizes[0].id) {
  Ui-Fail "window: This project's Shop is not the imported M61x1 shop, version 3"
}
if (Test-Path (Join-Path $work 'project\print-library\threads\shop-2.json')) {
  Ui-Fail 'window: the deleted list Shop (2) still has its file'
}
$export = Read-List (Join-Path $work 'shop-export.json')
if (@($export.sizes).Count -ne 2 -or $export.sizes[1].designation -ne 'M61x3 shop') {
  Ui-Fail "window: the export does not hold My library's list"
}

# 2. The panels in both layouts.
$shop = '{"format": "mitcad-thread-list", "schema": 1, "name": "Shop", "sizes": [' +
  '{"id": "shop-m61x2", "version": 1, "basis": "iso_metric", "designation": "M61x2 shop", "major": {"mm": 61}, "pitch": {"mm": 2}},' +
  '{"id": "shop-m61x1-5", "version": 1, "basis": "iso_metric", "designation": "M61x1.5 shop", "major": {"mm": 61}, "pitch": {"mm": 1.5}},' +
  '{"id": "shop-m10x0-6", "version": 1, "basis": "iso_metric", "designation": "M10x0.6 shop", "major": {"mm": 10}, "pitch": {"mm": 0.6}}]}'
foreach ($layout in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut "panels-$layout"
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
  $threads = Join-Path $work 'print-library\threads'
  New-Item -ItemType Directory -Force $threads | Out-Null
  New-Design $work
  [System.IO.File]::WriteAllText((Join-Path $threads 'shop.json'), $shop)
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_PRINT_LIBRARY_DIR = Join-Path $work 'print-library'
  Invoke-Script "thread-library-panels-$layout" 'thread-library-panels.mitcad-ui' @("--chrome=$layout")
  Ui-ExpectLog 'TestDriver: done' "${layout}: library sizes chosen, detached, saved; the suggestion built-in"
  Ui-StopApp
  $bench = Read-List (Join-Path $work 'project\print-library\threads\bench.json')
  if (@($bench.sizes).Count -ne 1 -or $bench.sizes[0].designation -ne 'M61x1 shop' -or
      $bench.sizes[0].major.mm -ne 61 -or $bench.sizes[0].pitch.mm -ne 1) {
    Ui-Fail "${layout}: Save as Size did not write This project's Bench"
  }
}
Write-Host 'PASS: Thread Library window and library sizes in the Thread and Hole panels'
