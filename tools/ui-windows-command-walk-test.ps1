# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/TestDriverWalk.cpp app/framework/WalkSettle.hpp
# check-all sources: app/commands app/files/FileCommands.cpp tools/ui-scripts/command-walk.mitcad-ui
# The command walk (mitcad#1473; a command smoke test since mitcad#2793, in
# place of the language walks): the menus, the Browser's rows and every
# command opened and closed again, in the tests' language (English) without
# the log of untranslated texts. It fails on a command that crashes MitCad,
# leaves something open or cannot be closed. The shared script is also run
# by tools/ui-command-walk.sh on Linux.
#
# In one piece it took 454 s, so it runs in four tests,
# app.ui-windows-command-walk-<part>, each a start of MitCad with the
# sections of the script that its "# part:" lines give the part (or "all"),
# as tools/ui-command-walk-lib.sh does on Linux:
#   model   the solid, surface and construction commands
#   view    the menus, the Browser's context menus, the view, inspection and
#           selection commands, a drawing's commands (the script's parts
#           "menus" and "view", the two short ones, in one start)
#   sketch  the sketch's commands
#   other   every command the others do not walk, a new one too
# Without -Part (by hand) the whole script. Every run fails when the script
# names a part that no test here walks, or when the tests registered in
# cmake/ui-tests/windows/ui-windows-command-walk.cmake are not these, so that
# no section falls out.
#
# Every translation lookup MitCad
# makes is recorded (mitcad#2755, MITCAD_RECORD_LOOKUPS) and written, sorted,
# to lookups.tsv beside the walk's log; the list the lookup check reads,
# app/translations/lookups.tsv, is the Linux walk's (docs/translations.md,
# "The lookup check").
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-command-walk-test.ps1 -App build\dev\mitcad.exe [-Part model|view|sketch|other] [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Part = '',
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-command-walk'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

# The tests' parts and the script's parts each of them walks.
$tests = [ordered]@{
  'model' = @('model')
  'view' = @('menus', 'view')
  'sketch' = @('sketch')
  'other' = @('other')
}
if ($Part -and -not $tests.Contains($Part)) { Ui-Fail "no part '$Part' of the command walk ($(@($tests.Keys) -join ', '))" }

Ui-Init $App $Out $QtBin @{}
# The Linux walk's tick and no multisampling (tools/ui-command-walk-lib.sh,
# mitcad#5989, mitcad#6235): the walk's own waits are the same at any tick,
# and it looks at no pixel of the view.
$env:MITCAD_TEST_STEP_MS = '20'
Add-Content -Encoding ascii (Join-Path $script:UiSettings 'Mitcad\Mitcad.ini') @('[view]', 'viewportAntialiasing=off')

$utf8 = New-Object System.Text.UTF8Encoding $false
$walkScript = Join-Path $PSScriptRoot 'ui-scripts/command-walk.mitcad-ui'
$steps = @([System.IO.File]::ReadAllLines($walkScript, $utf8))

# Part-Names line: the parts a "# part:" line names, nothing for another line.
function Part-Names([string]$Line) {
  if ($Line -cnotmatch '^# part: (.*)$') { return @() }
  return @($Matches[1] -split '[ ,]+' | Where-Object { $_ })
}

# Every part of the script lies in one of the tests, and each test walks one.
$named = @($steps | ForEach-Object { Part-Names $_ } | Where-Object { $_ -cne 'all' } | Sort-Object -Unique)
$walked = @($tests.Values | ForEach-Object { $_ } | Sort-Object)
if (($named -join ' ') -cne ($walked -join ' ')) {
  Ui-Fail "the walk script's parts ($($named -join ' ')) are not those the tests walk ($($walked -join ' '))"
}
$registration = Join-Path $PSScriptRoot '../cmake/ui-tests/windows/ui-windows-command-walk.cmake'
$registered = ''
if ([System.IO.File]::ReadAllText((Resolve-Path $registration).Path) -cmatch 'foreach\(mitcad_walk_part IN ITEMS ([a-z ]+)\)') {
  $registered = $Matches[1]
}
if ($registered -cne (@($tests.Keys) -join ' ')) {
  Ui-Fail "the registered parts of the command walk ($registered) are not $(@($tests.Keys) -join ' ')"
}

$env:MITCAD_TEST_INPUT = $walkScript
if ($Part) {
  # The lines before the first "# part:" line, and those of each section
  # that names one of the test's parts or "all".
  $on = $true
  $own = New-Object System.Collections.Generic.List[string]
  foreach ($line in $steps) {
    $names = @(Part-Names $line)
    if ($names.Count -gt 0) {
      $on = @($names | Where-Object { $_ -ceq 'all' -or $tests[$Part] -ccontains $_ }).Count -gt 0
    }
    if ($on) { $own.Add($line) }
  }
  $env:MITCAD_TEST_INPUT = Join-Path $script:UiOut "command-walk-$Part.mitcad-ui"
  [System.IO.File]::WriteAllLines($env:MITCAD_TEST_INPUT, $own.ToArray(), $utf8)
  Write-Host "--- the command walk's part ${Part}:"
  $own | Where-Object { $_ -cmatch '^walk-' } | ForEach-Object { Write-Host "     $_" }
}

$recorded = Join-Path $script:UiOut 'lookups-recorded.tsv'
Remove-Item -Force $recorded -ErrorAction SilentlyContinue
$env:MITCAD_RECORD_LOOKUPS = $recorded
Ui-StartApp 'walk' @('--ui=qt', '--no-mcp')
$null = $script:UiProcess.Handle
$limit = if ($Part) { 540000 } else { 1800000 }
if (-not $script:UiProcess.WaitForExit($limit)) { Ui-Fail 'the command walk timed out' }
if ($script:UiProcess.ExitCode -ne 0) {
  Ui-Fail "the command walk failed (exit code $($script:UiProcess.ExitCode))"
}
Ui-ExpectLog 'TestDriver: done' 'the steps of command-walk'

$lines = @(Ui-LogLines)
$commands = @($lines | Where-Object { $_ -cmatch '^Walk: [1-9][0-9]* commands$' })
if ($commands.Count -eq 0) { Ui-Fail 'no command was walked' }
$lines | Where-Object { $_ -cmatch '^Walk: [0-9]+ (menus|rows|commands)$' } |
  ForEach-Object { Write-Host "     $_" }

# The translation lookups (mitcad#2755), sorted as the Linux walk sorts them.
if (-not (Test-Path -LiteralPath $recorded) -or (Get-Item -LiteralPath $recorded).Length -eq 0) {
  Ui-Fail "the walk recorded no translation lookup ($recorded)"
}
$sorted = New-Object 'System.Collections.Generic.SortedSet[string]' ([System.StringComparer]::Ordinal)
foreach ($line in [System.IO.File]::ReadAllLines($recorded, $utf8)) {
  if ($line.Length -gt 0) { $null = $sorted.Add($line) }
}
$lookups = Join-Path $script:UiOut 'lookups.tsv'
[System.IO.File]::WriteAllLines($lookups, [string[]]@($sorted), $utf8)
Write-Host "     $($sorted.Count) translation lookups recorded: $lookups"

Ui-StopApp
Write-Host "PASS: command walk $Part"
