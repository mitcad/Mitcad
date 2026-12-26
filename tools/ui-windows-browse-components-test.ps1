# SPDX-License-Identifier: MIT
# check-all sources: app/files app/library app/MainWindow.cpp tools/cli
# Input-driven Windows UI test of Insert from Library as one window
# (mitcad#4070; Browse Components of mitcad#1283 and GitHub #136 before) in
# the build VM (tools/ui-windows-lib.ps1 says how the input is posted), as
# tools/ui-browse-components-test.sh does on Linux. Local folder sources
# only, no network, MitCad Cloud off; skipped where git is not installed
# (fetching a folder needs it): a library of a block and one of a plate.
#   1. Tools > Libraries (Alt+T, L) lists Insert from Library... once, as
#      its first entry; it opens the one window, titled Insert from
#      Library, without tabs: its Source filter offers All sources,
#      Installed and My own.
#   2. The window's Library Sources... opens the Library Sources window:
#      the default source (the parts library alone) removed, the two
#      libraries added; back in the window Update fetches both.
#   3. Both components in the one view; the search "plate" selects Boss
#      plate, and Insert places it.
#   4. The Favorites group empty says how to star; the block starred, then
#      Favorites lists it. Insert from Library (F12) and Community Library
#      (F7) open the same window (All sources while MitCad Cloud is off).
#   5. The Floating layout (--chrome=floating): Tools > Libraries lists
#      Insert from Library... once and opens the window.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-browse-components-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-browse-components'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{ 'insert.library_component' = 'F12'; 'tools.community_library' = 'F7' } -StepPause 0

$git = Get-Command git -ErrorAction SilentlyContinue
if (-not $git) {
  Write-Host 'note: git is not installed; libraries cannot be fetched, nothing to test'
  Write-Host 'PASS: UI Windows Insert from Library test (skipped)'
  exit 0
}
$cli = @('mitcad-cli.exe', '..\tools\cli\mitcad-cli.exe', 'tools\cli\mitcad-cli.exe') |
  ForEach-Object { Join-Path (Split-Path $script:UiApp) $_ } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $cli) { Ui-Fail "no mitcad-cli.exe beside $($script:UiApp)" }
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig ''
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
# The fetched libraries of the test's own.
$env:MITCAD_LIBRARIES_DIR = Join-Path $work 'cache'
# The labels' ellipsis, as the log has it (this file is ASCII).
$e = [string][char]0x2026

# Ui-LoggedAfter "text": the last line since the mark with the text.
function Ui-LoggedAfter([string]$Text) {
  return Ui-LogLines | Select-Object -Skip $script:UiMark | Where-Object { $_.Contains($Text) } | Select-Object -Last 1
}

# Git-Record folder: the folder's files recorded as one commit.
function Git-Record([string]$Folder, [string[]]$First = @()) {
  $steps = @()
  if ($First.Count -gt 0) { $steps += , $First }
  $steps += , @('add', '-A')
  $steps += , @('commit', '-q', '-m', 'Parts')
  foreach ($arguments in $steps) {
    $output = & $git.Source -C $Folder -c user.name=T -c user.email=t@example.invalid @arguments 2>&1
    if ($LASTEXITCODE -ne 0) { Ui-Fail "git $($arguments -join ' '): $($output -join ' / ')" }
  }
}

# A block (20 x 20 x 10), the design the libraries' components are.
$script = Join-Path $work 'block.json'
Set-Content -Encoding ascii $script @'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}
]
'@
$block = Join-Path $work 'block.mitcad'
$output = & $cli run $script --save $block
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $block)) { Ui-Fail "mitcad-cli run: $($output -join ' / ')" }

# Make-Library folder id name component title category: a library of the
# block as one component, recorded with git.
function Make-Library([string]$Folder, [string]$Id, [string]$Title, [string]$Component, [string]$Label,
                      [string]$Category) {
  $made = & $cli library init $Folder --id $Id --name $Title --license CC0-1.0
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli library init ${Id}: $($made -join ' / ')" }
  $made = & $cli library add $Folder $block --id $Component --name $Label --category $Category --license CC0-1.0
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli library add ${Component}: $($made -join ' / ')" }
  Git-Record $Folder
}
$blocks = Join-Path $work 'blocks'
$plates = Join-Path $work 'plates'
Make-Library $blocks 'test-blocks' 'Test blocks' 'block' 'Test block' 'blocks'
Make-Library $plates 'test-plates' 'Test plates' 'boss-plate' 'Boss plate' 'plates'
# Libraries-Menu: Tools > Libraries opened (Alt+T, L); Insert from
# Library... once, first; Browse Components... and Community Library... not
# in it.
function Libraries-Menu {
  Ui-Mark
  Ui-Step 'the Tools menu (Alt+T)'       { Ui-Key 'alt+t' }
  Ui-ExpectNew 'Tools menu: ' 'the Tools menu opened'
  Ui-Step 'Libraries (L)'                { Ui-Key 'l' }
  Ui-ExpectNew 'Libraries menu: ' 'the Libraries menu opened'
  $line = Ui-LoggedAfter 'Libraries menu: '
  $menu = $line.Substring($line.IndexOf('Libraries menu: ') + 'Libraries menu: '.Length)
  $count = ([regex]::Matches($menu, [regex]::Escape("Insert from Library$e"))).Count
  if ($count -ne 1) { Ui-Fail "Insert from Library... is $count times in the Libraries menu: '$menu'" }
  if (-not $menu.StartsWith("Insert from Library$e | - | ")) {
    Ui-Fail "Insert from Library... is not the menu's first entry: '$menu'"
  }
  # Submit to Community Library (mitcad#2776) is another command.
  if ($menu.Contains('Browse Components') -or $menu.Contains('| Community Library')) {
    Ui-Fail "the Libraries menu still has Browse Components or Community Library: '$menu'"
  }
  Write-Host "ok   Insert from Library... once, first"
}

# Type-Ahead text: typed into the group tree after it has the focus.
function Type-Ahead([string]$Text) {
  Start-Sleep -Milliseconds 500
  Ui-Type $Text
}

# Add-Source path: Add URL in Library Sources... (open), then back to it.
function Add-Source([string]$Path) {
  Ui-Step 'Add URL (Alt+A)'              { Ui-Key 'alt+a' }
  Ui-FocusDialog '^Add Library$'
  Ui-Step 'the folder'                   { Ui-Type $Path; Ui-Key 'Return' }
  Ui-FocusDialog '^Library Sources$'
  Ui-ExpectNew "Library source added: $Path" 'the source added'
}

Ui-StartApp 'browse-components' @('--open', $block)

Write-Host '--- 1. Tools > Libraries: Insert from Library... once'
Ui-FocusMain
Libraries-Menu
Ui-Mark
Ui-Step 'Insert from Library... (I)'     { Ui-Key 'i' }
Ui-FocusDialog '^Insert from Library$'
Ui-ExpectNew 'Library browser sources: All sources | Installed | My own' 'one window, the Source filter without Community while MitCad Cloud is off'
Ui-ExpectNew 'Library browser source: all' 'All sources first'
Ui-ExpectNew 'Part picker opened: 0 parts for Insert from Library' 'one window, titled Insert from Library'

Write-Host '--- 2. Library Sources... from the window'
Ui-Mark
Ui-Step 'Library Sources... (Alt+B)'     { Ui-Key 'alt+b' }
Ui-FocusDialog '^Library Sources$'
Ui-ExpectNew 'Library browser: Library Sources opened' "the window's button opened it"
Ui-ExpectNew 'Library source https://github.com/mitcad/parts.git (on): not fetched' 'the default source listed'
Ui-Step 'remove the default (Alt+R)'     { Ui-Key 'alt+r' }
Ui-ExpectNew 'Library source removed: https://github.com/mitcad/parts.git' 'the default removed'
Add-Source $blocks
Add-Source $plates
Ui-Step 'close (Alt+C)'                  { Ui-Key 'alt+c' }
Ui-FocusDialog '^Insert from Library$'
Ui-Mark
Ui-Step 'Update (Alt+U)'                 { Ui-Key 'alt+u' }
Ui-ExpectNew "Library fetched: library Test blocks (test-blocks) from $blocks" "the block's library fetched" 30
Ui-ExpectNew "Library fetched: library Test plates (test-plates) from $plates" "the plate's library fetched" 30
Ui-ExpectNew 'Library fetch of 2 source(s): 0 failed' 'no failures' 30
Ui-ExpectNew 'Library browser update report: ' "Update's report" 30
Ui-ExpectNew 'report: Updated: Test blocks ' 'the libraries got named'
Ui-FocusDialog '^Update$'
Ui-Step 'close the report (Return)'      { Ui-Key 'Return' }
Ui-FocusDialog '^Insert from Library$'

Write-Host '--- 3. One view: both components, Insert'
Ui-ExpectNew "Library search '': 2 components, 0 hidden by the licence" "both libraries' components in one view"
Ui-ExpectNew 'Library browser button: Insert' 'Insert for a component'
Ui-Mark
Ui-Step 'search plate (Alt+S)'           { Ui-Key 'alt+s'; Ui-Type 'plate' }
Ui-ExpectNew "Library search 'plate': 1 components, 0 hidden by the licence" 'the search finds the plate'
Ui-ExpectNew 'Library browser selected test-plates/boss-plate: version ' 'Boss plate selected'
Ui-Mark
Ui-Step 'Insert (Alt+I)'                 { Ui-Key 'alt+i' }
Ui-FocusMain
Ui-ExpectNew 'Part picker chose test-plates/boss-plate' 'chosen in the window'
Ui-ExpectNew 'Command Place Component started' 'Place Component opens (mitcad#6923)'
Ui-Step 'place it at the origin (Enter)' { Ui-Key 'Return' }
Ui-ExpectNew 'Inserted component Boss plate (linked) from test-plates ' 'Boss plate inserted'

Write-Host '--- 4. Favorites in the group tree, and the other commands'
Libraries-Menu
Ui-Mark
Ui-Step 'Insert from Library... (I)'     { Ui-Key 'i' }
Ui-FocusDialog '^Insert from Library$'
Ui-Mark
Ui-Step 'Favorites (Alt+O, F)'           { Ui-Key 'alt+o'; Type-Ahead 'F' }
Ui-ExpectNew 'Part picker group Favorites: 0 parts' 'nothing starred yet'
Ui-ExpectNew 'Library browser empty: no favorites' 'its empty list says how to star'
Ui-Mark
Ui-Step 'All components (Alt+O, A)'      { Ui-Key 'alt+o'; Type-Ahead 'A' }
Ui-ExpectNew 'Part picker group All components: ' 'every component'
Ui-Step 'search block (Alt+S)'           { Ui-Key 'alt+s'; Ui-Type 'block' }
Ui-ExpectNew 'Library browser selected test-blocks/block: version ' 'the block selected'
Ui-Mark
Ui-Step 'star it (Ctrl+D)'               { Ui-Key 'ctrl+d' }
Ui-ExpectNew 'Part picker star block on' 'the block starred'
Ui-Step 'clear the search'               { Ui-Key 'ctrl+a'; Ui-Key 'BackSpace' }
Ui-Mark
Ui-Step 'Favorites (Alt+O, F)'           { Ui-Key 'alt+o'; Type-Ahead 'F' }
Ui-ExpectNew 'Part picker group Favorites: 1 parts, first test-blocks/block' 'Favorites lists the starred block'
Ui-Step 'close (Escape)'                 { Ui-Key 'Escape' }
Ui-FocusMain
Ui-Mark
Ui-Step 'Insert from Library (F12)'      { Ui-Key 'F12' }
Ui-FocusDialog '^Insert from Library$'
Ui-ExpectNew 'Library browser source: all' 'Insert from Library opens the same window'
Ui-Step 'close (Escape)'                 { Ui-Key 'Escape' }
Ui-FocusMain
Ui-Mark
Ui-Step 'Community Library (F7)'         { Ui-Key 'F7' }
Ui-FocusDialog '^Insert from Library$'
Ui-ExpectNew 'Community Library: MitCad Cloud is off, all sources shown' 'Community Library while MitCad Cloud is off'
Ui-ExpectNew 'Library browser source: all' 'the same window with All sources'
Ui-Step 'close (Escape)'                 { Ui-Key 'Escape' }
Ui-FocusMain

Write-Host '--- 5. The Floating layout'
Ui-StopApp
Ui-StartApp 'browse-components-floating' @('--open', $block, '--chrome=floating')
Ui-FocusMain
Libraries-Menu
Ui-Mark
Ui-Step 'Insert from Library... (I)'     { Ui-Key 'i' }
Ui-FocusDialog '^Insert from Library$'
Ui-ExpectNew 'Library browser source: all' 'the window opened in the Floating layout'
Ui-Step 'close (Escape)'                 { Ui-Key 'Escape' }
Ui-FocusMain

Ui-Finish 'UI Windows Insert from Library test'
