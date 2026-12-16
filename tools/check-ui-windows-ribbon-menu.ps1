# SPDX-License-Identifier: MIT
# The Windows UI test library counts a toolbar group menu's rows as the keys
# go through them, a submenu counting as one row (mitcad#4017; the ctest
# repo.ui-windows-ribbon-menu), as the Linux one does since mitcad#4010
# (tools/check-ui-ribbon-menu.sh). The ribbon logs a submenu as
# "Mirror > [Plane | Line]" (menuEntries in app/framework/Ribbon.cpp), and
# the library split the line on every " | ": each of the submenu's entries
# counted as a row, so every entry below the submenu got too many Down
# presses, and the disabled rows were counted against the wrong rows.
# Checked without the app: the script dot-sources tools/ui-windows-lib.ps1,
# writes the menu lines a case gives into a log of its own (as the app
# would when the menu opens), and counts the Down presses for an entry as
# the drawing tests' Drawing-Tool does (its row among Ui-RibbonMenuRows'
# rows without separators, plus one, less Ui-RibbonMenuSkipped's disabled
# rows above it):
#
# - rows: Ui-RibbonMenuRows names each row once, a submenu (nested ones
#   too) by its name without its entries, a separator as "-"; a menu of one
#   row is that one name;
# - below-submenu, below-nested: an entry below a submenu of several
#   entries is reached with one Down press per row above it and its own;
# - disabled-below-submenu, disabled-submenu: the disabled rows logged just
#   before the menu are passed over by name, a disabled submenu as one row,
#   and an entry of a submenu does not count as a disabled row of the same
#   name;
# - plain, disabled-plain, same-name: menus without submenus, as the current
#   callers have them, are counted as before;
# - missing: an entry that is not in the menu has no row.
#
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File tools\check-ui-windows-ribbon-menu.ps1 [-Out dir]
#   its scratch log in dir, overwritten by each run.
param(
  [string]$Out = (Join-Path $PSScriptRoot '..\build\ui-windows-ribbon-menu-self-test'))

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

New-Item -ItemType Directory -Force -Path $Out | Out-Null
$script:UiLog = Join-Path $Out 'menu.log'
$script:Failures = 0

function Fail([string]$Message) {
  Write-Host "FAIL: $Message"
  $script:Failures++
}

# Downs "entry" "TAB/GROUP" lines...: the menu lines logged (the log
# overwritten with them), then the Down presses that reach the entry as the
# drawing tests count them, or -1 when the entry is not a row of the menu.
function Downs([string]$Entry, [string]$Path, [string[]]$Lines) {
  Set-Content -Encoding ascii -Path $script:UiLog -Value (@("Ribbon $Path at 10,20") + $Lines)
  $menu = "$(Ui-LastLineWith "Ribbon menu ${Path}: ")"
  $entries = $menu.Substring($menu.IndexOf("Ribbon menu ${Path}: ") + "Ribbon menu ${Path}: ".Length)
  $rows = @(Ui-RibbonMenuRows $entries | Where-Object { $_ -ne '-' })
  $row = -1
  for ($i = 0; $i -lt $rows.Count; $i++) {
    if ($rows[$i] -eq $Entry -or $rows[$i].StartsWith("$Entry (")) { $row = $i; break }
  }
  if ($row -lt 0) { return -1 }
  return $row + 1 - (Ui-RibbonMenuSkipped $Path $row)
}

function Expect-Downs([string]$Case, [int]$Want, [string]$Entry, [string]$Path, [string[]]$Lines) {
  $got = Downs $Entry $Path $Lines
  if ($got -ne $Want) { Fail "${Case}: $got Down presses for $Entry, not $Want" }
}

# The rows of a logged menu.
$got = @(Ui-RibbonMenuRows 'Press Pull | Mirror > [Plane | Line | Point] | - | Pattern > [Rectangular | Along > [Path | Curve] | Circular] | Fillet... | Shell')
$want = @('Press Pull', 'Mirror', '-', 'Pattern', 'Fillet...', 'Shell')
if (($got -join '|') -cne ($want -join '|') -or $got.Count -ne $want.Count) {
  Fail "rows: '$($got -join '|')', not '$($want -join '|')'"
}
$got = @(Ui-RibbonMenuRows 'Measure')
if ($got.Count -ne 1 -or $got[0] -cne 'Measure') { Fail "rows of one: '$($got -join '|')', not 'Measure'" }
$got = @(Ui-RibbonMenuRows 'Mirror > [Plane | Line]')
if ($got.Count -ne 1 -or $got[0] -cne 'Mirror') { Fail "a submenu alone: '$($got -join '|')', not 'Mirror'" }

# An entry below a submenu of three entries: Press Pull, Mirror, Fillet
# (splitting on every " | " counted five rows).
Expect-Downs 'below-submenu' 3 'Fillet' 'SOLID/MODIFY' @(
  'Ribbon menu SOLID/MODIFY: Press Pull | Mirror > [Plane | Line | Point] | - | Fillet | Shell')
# Below a submenu with a submenu of its own: A, Pattern, Shell.
Expect-Downs 'below-nested' 3 'Shell' 'SOLID/MODIFY' @(
  'Ribbon menu SOLID/MODIFY: A | Pattern > [Rectangular | Along > [Path | Curve] | Circular] | - | Shell')
# A disabled row below the submenu is passed over; the disabled list names
# rows only, so "Line" (an entry of the submenu too) is the row Line: Press
# Pull, Mirror, (Line), Fillet.
Expect-Downs 'disabled-below-submenu' 3 'Fillet' 'SOLID/MODIFY' @(
  'Ribbon menu disabled SOLID/MODIFY: Line',
  'Ribbon menu SOLID/MODIFY: Press Pull | Mirror > [Plane | Line] | Line | Fillet')
# A disabled submenu is one row passed over: Press Pull, (Mirror), Fillet.
Expect-Downs 'disabled-submenu' 2 'Fillet' 'SOLID/MODIFY' @(
  'Ribbon menu disabled SOLID/MODIFY: Mirror',
  'Ribbon menu SOLID/MODIFY: Press Pull | Mirror > [Plane | Line | Point] | Fillet')
# An entry of a submenu is no disabled row: Press Pull, Mirror, Fillet.
Expect-Downs 'submenu-entry-not-disabled-row' 3 'Fillet' 'SOLID/MODIFY' @(
  'Ribbon menu disabled SOLID/MODIFY: Point',
  'Ribbon menu SOLID/MODIFY: Press Pull | Mirror > [Plane | Line | Point] | Fillet')
# The current callers' menus, without submenus, as before: a separator is
# no row, a disabled row is passed over (mitcad#2446), a name another
# command shares has its place after it (mitcad#718).
Expect-Downs 'plain' 2 'Add Revision...' 'DRAWING/SHEET' @(
  'Ribbon menu DRAWING/SHEET: Sheet... | - | Add Revision...')
Expect-Downs 'disabled-plain' 3 'Section View' 'DRAWING/CREATE' @(
  'Ribbon menu disabled DRAWING/CREATE: Flat Pattern View',
  'Ribbon menu DRAWING/CREATE: Base View | Projected View | Flat Pattern View | Section View')
Expect-Downs 'same-name' 2 'Bill of Materials' 'DRAWING/TABLES' @(
  'Ribbon menu DRAWING/TABLES: Hole Table | Bill of Materials (Drawing)')
Expect-Downs 'first-row' 1 'Dimension' 'DRAWING/DIMENSIONS' @(
  'Ribbon menu DRAWING/DIMENSIONS: Dimension | Ordinate | Baseline')
# Not in the menu, not even as an entry of its submenu.
Expect-Downs 'missing' (-1) 'Extrude' 'SOLID/MODIFY' @(
  'Ribbon menu SOLID/MODIFY: Press Pull | Mirror > [Extrude | Line] | Fillet')

if ($script:Failures -ne 0) {
  Write-Host "$($script:Failures) check(s) failed"
  exit 1
}
Write-Host 'ok   a toolbar group menu''s entry is reached by its row, a submenu counting as one'
exit 0
