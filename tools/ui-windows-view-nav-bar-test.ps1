# SPDX-License-Identifier: MIT
# check-all sources: app/view/NavigationBar.cpp app/view/NavigationBar.hpp app/MainWindowNavigationBar.cpp
# check-all sources: app/view/ViewController.cpp app/framework/FloatingLayout.cpp app/MainWindow.cpp
# check-all sources: app/OcctViewer.cpp app/sketch/SketchPalette.cpp
# Input-driven Windows UI test of the navigation bar at the bottom of the
# view (mitcad#1086) in the build VM (tools/ui-windows-lib.ps1 says how the
# input is posted), in the Floating and the Docked layout:
#   1. The bar is shown (a card in the Floating layout, in the status bar
#      in the Docked layout) with Look At, Fit, Visual Style, Layout Grid
#      and Snap to Grid; Fit's tooltip gives its shortcut.
#   2. Snap to Grid in the bar and in the View menu stay in step: the bar's
#      button turns the View menu's action off, the View menu's command (by
#      its shortcut, the same action) turns the bar's button on. Layout
#      Grid likewise. The View menu's Wireframe is the bar's style; the
#      bar's list has Wireframe with Visible Edges Only (mitcad#2155), which
#      chosen is the bar's style, also after a restart.
#   3. Fit in the bar fits the view.
#   4. In a sketch on XZ, after Isometric View, the bar's Look At looks at
#      the sketch plane (from FRONT, along 0 1 0); the Sketch Palette's
#      Snap to grid is the bar's Snap to Grid.
#   5. Preferences > 3D View > Show the navigation bar off hides the bar,
#      on shows it again.
# The bar's list opens by its click and is closed with Esc; the style is
# chosen by its command here, in the list by the Linux counterpart,
# tools/ui-view-nav-bar-test.sh.
# The bar's buttons are clicked through Bar-Click: the bar moves when the
# start hint leaves the message band, and a click that missed the moved
# button is sent again to its new place, as the app logged it (mitcad#5331,
# mitcad#5846; bar_click in the Linux test).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-view-nav-bar-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-view-nav-bar'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{ 'sketch.create' = 'F7'; 'view.snap_grid' = 'F8'; 'view.grid' = 'F3';
  'view.style.wireframe' = 'Shift+F5'; 'view.style.visible_edges' = 'Shift+F11'; 'view.iso' = 'F12';
  'view.style.wireframe_visible' = 'Shift+F7';
  'tools.preferences.view3d' = 'Shift+F8' } -StepPause 0

# Expect-States grid snap style description: the bar's last states line, as
# the bar's buttons and the View menu's actions have them.
function Expect-States([string]$Grid, [string]$Snap, [string]$Style, [string]$Description) {
  Ui-ExpectNew "Navigation bar states: Layout Grid $Grid (View menu $Grid), Snap to Grid $Snap (View menu $Snap), Visual Style $Style" $Description
}

# Bar-Place NAME [from]: the place of the bar's button NAME (@(x, y)) that
# was logged last, in the whole log or in its lines from index `from` on
# (a mark, Ui-Mark); $null when none.
function Bar-Place([string]$Name, [int]$From = 0) {
  $lines = @(Ui-LogLines)
  $pattern = '^Navigation bar ' + [regex]::Escape($Name) + ' at (-?\d+),(-?\d+)$'
  for ($n = $lines.Count - 1; $n -ge [Math]::Max(0, $From); $n--) {
    $match = [regex]::Match($lines[$n], $pattern)
    if ($match.Success) { return @([int]$match.Groups[1].Value, [int]$match.Groups[2].Value) }
  }
  return $null
}

# Bar-MovedOff @(x, y) @(x, y): the second place is more than 10 px from the
# first along x or y, outside a button centred on the first.
function Bar-MovedOff([int[]]$From, [int[]]$To) {
  return ([Math]::Abs($To[0] - $From[0]) -gt 10) -or ([Math]::Abs($To[1] - $From[1]) -gt 10)
}

# Bar-Click NAME "step" "hit" "description": a mark, then a click on the
# bar's button NAME where it was logged last, waited for until the app logs
# `hit`, the line it writes as the click reaches the button (the button's
# "Navigation bar: Fit"; the Visual Style drop-down's "Context menu: ",
# logged as the list is about to show), up to 6 s, as Ui-ExpectNew waits.
# The bar moves while the test runs (mitcad#5331): the start hint leaves the
# message band after its 6 s, the band frees its row above the Timeline and
# the Floating layout lowers the bar's card by the row. A click sent to the
# place logged before that move but handled after it lands on the view, and
# no hit follows. The app logs the button's new place as it moves
# ("Navigation bar NAME at x,y"), in the order it handles the move and the
# click: a new place more than 10 px away (half a button) logged before any
# hit is that miss, and the button is clicked again at its new place. A
# move after the hit, or one within the button, does not click twice. As
# bar_click in tools/ui-view-nav-bar-test.sh.
function Bar-Click([string]$Name, [string]$Step, [string]$Hit, [string]$Description) {
  # Not $Name in the step's block: Ui-Step runs it in a scope below its own,
  # whose $Name is the step's description.
  $barButton = "Navigation bar $Name"
  Ui-Mark
  $start = $script:UiMark
  $at = Bar-Place $Name
  Ui-Step $Step { Ui-ClickLogged $barButton }
  $clock = [Diagnostics.Stopwatch]::StartNew()
  do {
    $lines = @(Ui-LogLines)
    for ($n = [Math]::Max(0, $start); $n -lt $lines.Count; $n++) {
      if ($lines[$n].Contains($Hit)) { Write-Host "ok   $Description"; return }
    }
    $new = Bar-Place $Name $start
    if ($null -ne $new -and $null -ne $at -and (Bar-MovedOff $at $new)) {
      Write-Host "note: the bar's $Name moved from $($at -join ',') to $($new -join ',') before the click reached it"
      $at = $new
      # From the last line, as Ui-Mark: lines from here on are the new
      # click's.
      $start = $lines.Count - 1
      Ui-Step "$Step, at its new place" { Ui-ClickLogged $barButton }
      $clock.Restart()
      continue
    }
    Start-Sleep -Milliseconds 50
  } while ($clock.ElapsedMilliseconds -lt 6000)
  Ui-Fail "${Description}: '$Hit' not in the log since the click"
}

# Toggle-Preference on|off: Preferences on its 3D View page, Show the
# navigation bar (Alt+V), OK.
function Toggle-Preference([string]$Layout, [string]$Shown) {
  Ui-Mark
  Ui-Step 'Preferences: 3D View (Shift+F8)' { Ui-Key 'shift+F8' }
  Ui-ExpectNew 'Preferences opened: 3D View, ' "${Layout}: Preferences on its 3D View page"
  Ui-FocusDialog '^Preferences$'
  Ui-Step 'Show the navigation bar (Alt+V)' { Ui-Key 'alt+v' }
  Ui-Step 'OK (Enter)'                    { Ui-Key 'Return' }
  Ui-FocusMain
  Ui-ExpectNew "Preferences: navigation bar $Shown" "${Layout}: the preference saved ($Shown)"
}

function Round([string]$Layout, [string]$Chrome, [string]$Place) {
  Write-Host "--- The $Layout layout"
  Ui-StartApp "view-nav-bar-$Chrome" @("--chrome=$Chrome")
  Ui-ExpectLog "Navigation bar shown ($Place) at " "${Layout}: the navigation bar is shown ($Place)"
  foreach ($button in @('Look At', 'Fit', 'Visual Style', 'Layout Grid', 'Snap to Grid')) {
    Ui-ExpectLog "Navigation bar $button at " "${Layout}: the bar has $button"
  }
  if ($Chrome -eq 'floating') {
    Ui-ExpectLog '; navigationBar ' "${Layout}: the bar's card among the Floating cards"
  }
  Ui-ExpectLog '| Fit (F6) |' "${Layout}: Fit's tooltip gives its shortcut"
  $script:UiMark = 0
  Expect-States 'on' 'on' 'Shaded with Visible Edges Only' "${Layout}: the grid and the snap on, the default style"

  Write-Host '--- Snap to Grid, Layout Grid and the style in step with the View menu'
  Bar-Click 'Snap to Grid' 'Snap to Grid (bar)' 'Navigation bar: Snap to Grid' "${Layout}: the bar's Snap to Grid clicked"
  Ui-ExpectNew 'Snap to grid off' "${Layout}: snap off"
  Expect-States 'on' 'off' 'Shaded with Visible Edges Only' "${Layout}: the View menu's Snap to Grid off with the bar's"
  Ui-Mark
  Ui-Step 'Snap to Grid (View menu command, F8)' { Ui-Key 'F8' }
  Ui-ExpectNew 'Snap to grid on' "${Layout}: snap on from the View menu's command"
  Expect-States 'on' 'on' 'Shaded with Visible Edges Only' "${Layout}: the bar's Snap to Grid on with the View menu's"
  Bar-Click 'Layout Grid' 'Layout Grid (bar)' 'Navigation bar: Layout Grid' "${Layout}: the bar's Layout Grid clicked"
  Ui-ExpectNew 'Layout grid off' "${Layout}: the grid off"
  Expect-States 'off' 'on' 'Shaded with Visible Edges Only' "${Layout}: the View menu's Layout Grid off with the bar's"
  Ui-Mark
  Ui-Step 'Layout Grid (View menu command, F3)' { Ui-Key 'F3' }
  Ui-ExpectNew 'Layout grid on' "${Layout}: the grid on from the View menu's command"
  Expect-States 'on' 'on' 'Shaded with Visible Edges Only' "${Layout}: the bar's Layout Grid on with the View menu's"
  Ui-Mark
  Ui-Step 'Wireframe (View menu command, Shift+F5)' { Ui-Key 'shift+F5' }
  Expect-States 'on' 'on' 'Wireframe' "${Layout}: the bar's style is the View menu's Wireframe"
  # The sixth style (mitcad#2155): in the bar's list (logged as it opens),
  # chosen by its command, kept after a restart.
  Bar-Click 'Visual Style' 'Visual Style (bar)' 'Context menu: ' "${Layout}: the bar's list shown"
  Ui-ExpectNew '| Wireframe with Hidden Edges | Wireframe with Visible Edges Only' "${Layout}: the bar's list has the new style last"
  # An open menu takes the keys (the shortcut below was lost in it,
  # mitcad#2248): Esc closes the list; with the list already closed it
  # only reaches the idle view.
  Ui-Step 'close the list (Esc)'          { Ui-Key 'Escape' }
  Start-Sleep -Milliseconds 300
  Ui-Mark
  Ui-Step 'Wireframe with Visible Edges Only (Shift+F7)' { Ui-Key 'shift+F7' }
  Ui-ExpectNew 'Visual style Wireframe with Visible Edges Only' "${Layout}: Wireframe with Visible Edges Only chosen"
  Expect-States 'on' 'on' 'Wireframe with Visible Edges Only' "${Layout}: the bar's style is Wireframe with Visible Edges Only"
  Ui-StartApp "view-nav-bar-$Chrome-restart" @("--chrome=$Chrome")
  Ui-ExpectLog "Navigation bar shown ($Place) at " "${Layout}: the bar shown after the restart"
  $script:UiMark = 0
  Expect-States 'on' 'on' 'Wireframe with Visible Edges Only' "${Layout}: the style kept after a restart"
  Ui-Mark
  Ui-Step 'Shaded with Visible Edges Only (Shift+F11)' { Ui-Key 'shift+F11' }
  Expect-States 'on' 'on' 'Shaded with Visible Edges Only' "${Layout}: the default style again"

  Write-Host '--- Fit'
  Bar-Click 'Fit' 'Fit (bar)' 'Navigation bar: Fit' "${Layout}: the bar's Fit clicked"
  Ui-ExpectNew 'Fit: everything shown' "${Layout}: the view fitted"

  Write-Host '--- In a sketch'
  Ui-Mark
  Ui-Step 'create sketch on XZ (F7)'      { Ui-CreateSketch 'F7' 'xz' }
  Ui-ExpectNew 'Sketch plane seen from FRONT (along 0 1 0)' "${Layout}: the XZ sketch seen from FRONT"
  Ui-ExpectLog 'Palette paletteGrid at' "${Layout}: the palette's Snap to grid is laid out"
  Ui-Mark
  Ui-Step 'isometric view (F12)'          { Ui-Key 'F12' }
  Ui-ExpectNew 'Camera direction' "${Layout}: the view turned away from the sketch" 8
  if ((Ui-LastMatch 'Navigation bar (shown|hidden)') -ne 'shown') {
    Ui-Fail "${Layout}: the bar is not shown in the sketch"
  }
  Bar-Click 'Look At' 'Look At (bar)' 'Navigation bar: Look At' "${Layout}: the bar's Look At clicked"
  Ui-ExpectNew 'Look at sketch' "${Layout}: the bar's Look At looks at the sketch"
  Ui-ExpectNew 'Sketch plane seen from FRONT (along 0 1 0)' "${Layout}: the sketch plane seen from FRONT again"
  if ($Chrome -eq 'floating') {
    # Snap to (mitcad#5804) comes after Show, below the short card's sight:
    # Show folded first, unfolded again after the snap steps.
    Ui-Mark
    Ui-Step 'fold Show (palette heading)'  { Ui-ClickLogged 'Palette heading Show' }
    Ui-ExpectNew 'Palette section Show folded' "${Layout}: Show folded, Snap to moves up"
    Ui-ExpectNew 'Palette paletteGrid at' "${Layout}: the palette's Snap to grid laid out again"
  }
  Ui-Mark
  Ui-Step 'Snap to grid (palette)'        { Ui-ClickLogged 'Palette paletteGrid' }
  Ui-ExpectNew 'Snap to grid off' "${Layout}: snap off from the palette"
  Expect-States 'on' 'off' 'Shaded with Visible Edges Only' "${Layout}: the bar's Snap to Grid off with the palette's"
  Bar-Click 'Snap to Grid' 'Snap to Grid (bar, in the sketch)' 'Navigation bar: Snap to Grid' "${Layout}: the bar's Snap to Grid clicked in the sketch"
  Ui-ExpectNew 'Snap to grid on' "${Layout}: snap on from the bar in the sketch"
  Expect-States 'on' 'on' 'Shaded with Visible Edges Only' "${Layout}: snap on again"
  if ($Chrome -eq 'floating') {
    Ui-Mark
    Ui-Step 'unfold Show (palette heading)' { Ui-ClickLogged 'Palette heading Show' }
    Ui-ExpectNew 'Palette section Show shown' "${Layout}: Show unfolded again"
  }
  Ui-Mark
  Ui-Step 'finish sketch (Ctrl+Enter)'    { Ui-Key 'ctrl+Return' }
  Ui-ExpectNew 'Sketch finished' "${Layout}: the sketch finished"

  Write-Host '--- The preference'
  Toggle-Preference $Layout 'hidden'
  Ui-ExpectNew 'Navigation bar hidden' "${Layout}: the bar hidden"
  Toggle-Preference $Layout 'shown'
  Ui-ExpectNew "Navigation bar shown ($Place) at " "${Layout}: the bar shown again"
  Ui-StopApp
}

Round 'Floating' 'floating' 'card'
Round 'Docked' 'docked' 'status bar'

Ui-Finish 'UI Windows view navigation bar test'
