# SPDX-License-Identifier: MIT
# check-all sources: app/build/BuildLists.cpp app/build/ProjectBom.cpp app/files/MainWindowProjectBom.cpp
# check-all sources: app/files/ProjectSettings.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/bom-edit.mitcad-ui tools/ui-scripts/bom-edit-assembly.json
# check-all sources: tools/ui-scripts/bom-edit-bracket.json
# Editing the Bill of Materials (mitcad#3538; its UI test mitcad#3601) in
# the build VM, Docked and Floating, as tools/ui-bom-edit-test.sh on Linux:
# the shared steps tools/ui-scripts/bom-edit.mitcad-ui on a project Bench
# that mitcad-cli makes for each run (assembly.mitcad, open, with a drawing
# of a Bill of Materials and its balloons, and parts/bracket.mitcad): Part
# Number, Supplier and a property column typed in their cells, the
# drawing's table and balloons after the number changed, Project Settings'
# Part numbering section, the Project scope with a taken number refused, a
# cell of the design that is not open set in its file, and Assign Missing
# Part Numbers giving three distinct numbers.
#
# The test's folders are under the system's temporary folder, outside any git
# checkout (mitcad#1574).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-bom-edit-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-bom-edit'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}

$work = Join-Path $env:TEMP ('mitcad-ui-bom-edit-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
# git's configuration of the test's own: the project's author.
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig "[user]`n`tname = Windows Tester`n`temail = windows@example.invalid`n[init]`n`tdefaultBranch = main`n"
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
foreach ($name in 'EMAIL', 'GIT_AUTHOR_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_NAME', 'GIT_COMMITTER_EMAIL', 'MITCAD_GIT') {
  Remove-Item "env:$name" -ErrorAction SilentlyContinue
}
$env:MITCAD_PROJECTS_DIR = Join-Path $work 'projects'
New-Item -ItemType Directory -Force $env:MITCAD_PROJECTS_DIR | Out-Null
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/bom-edit.mitcad-ui'

# The number the last "Build BOM part number" line gives the row.
function Last-Number([string]$Row) {
  $last = ''
  foreach ($line in @(Ui-LogLines)) {
    if ($line.StartsWith("Build BOM part number: ${Row}: ")) { $last = $line.Substring($line.LastIndexOf(': ') + 2) }
  }
  return $last
}

# The shared steps in a new copy of the project, the window Docked or
# Floating, until the app exits.
function Run-Layout([string]$Layout) {
  $dir = Join-Path $work $Layout
  $bench = Join-Path $dir 'Bench'
  New-Item -ItemType Directory -Force (Join-Path $bench 'parts') | Out-Null
  $assembly = Join-Path $bench 'assembly.mitcad'
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/bom-edit-assembly.json') --save $assembly
  if ($LASTEXITCODE -ne 0) { Ui-Fail "${Layout}: the open design was not made" }
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/bom-edit-bracket.json') --save (Join-Path $bench 'parts\bracket.mitcad')
  if ($LASTEXITCODE -ne 0) { Ui-Fail "${Layout}: the other design was not made" }
  & $Cli project create $bench --author 'Windows Tester <windows@example.invalid>'
  if ($LASTEXITCODE -ne 0) { Ui-Fail "${Layout}: the project was not made" }
  Write-Host "ok   ${Layout}: the project is made"
  # Forward slashes, as the app writes paths.
  $env:MITCAD_TEST_WORK = $dir.Replace('\', '/')
  Ui-StartApp "bom-edit-$Layout" @('--ui=qt', '--no-mcp', "--chrome=$Layout", '--open', $assembly)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "${Layout}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Layout}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Build BOM cell set: Base Part Number: BASE-1' "${Layout}: Base's Part Number set in its cell"
  Ui-ExpectLog 'Build BOM cell refused: Base Part Number: BASE-1 is taken' "${Layout}: a number another part has refused"
  Ui-ExpectLog 'Build BOM: parts/bracket.mitcad changed and saved: Set Supplier of Bracket' "${Layout}: a cell of the design that is not open set in its file"
  $numbers = @((Last-Number 'assembly/Rail'), (Last-Number 'bracket/Base'), (Last-Number 'bracket/Bracket')) |
    Where-Object { $_ -match '^BN-000[123]-A$' } | Sort-Object -Unique
  if (@($numbers).Count -ne 3) { Ui-Fail "${Layout}: the parts were not given three distinct numbers ($($numbers -join ', '))" }
  Write-Host "ok   ${Layout}: three distinct numbers assigned"
  Ui-ExpectLog 'TestDriver: done' "${Layout}: every step of the Bill of Materials editing passed"
  Ui-StopApp
}

try {
  Run-Layout 'docked'
  Run-Layout 'floating'
} finally {
  Ui-StopApp
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
Write-Host 'PASS: Bill of Materials editing'
