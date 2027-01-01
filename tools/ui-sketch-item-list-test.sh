#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchItemList.cpp app/sketch/SketchItemList.hpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp app/sketch/SketchReveal.cpp
# check-all sources: app/sketch/SketchModel.cpp app/sketch/DrawTools.cpp app/MainWindow.cpp app/MainWindowSketchCancel.cpp
# check-all sources: app/commands/EqualSpacingCommands.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: core/sketch/src/order.rs core/sketch/src/steps.rs core/model-api/src/sketch.rs
# check-all sources: core/model-api/src/dispatch.rs core/model-api/src/parts/model.rs core/model/src/document.rs
# check-all sources: tools/ui-scripts/sketch-item-list.mitcad-ui tools/ui-scripts/sketch-item-list.json
# check-all sources: app/browser/FeatureStatus.cpp app/framework/Icons.cpp app/framework/FloatingLayout.cpp
# check-all sources: tools/ui-scripts/sketch-item-list-reach.mitcad-ui tools/ui-scripts/sketch-item-list-reach.json
# check-all sources: tools/ui-scripts/sketch-item-list-reach-docked.mitcad-ui app/browser/MainWindowSketchSteps.cpp
# check-all sources: app/framework/GlassCard.cpp app/framework/TestDriverPointer.cpp
# check-all sources: app/browser/TimelineWindow.cpp app/browser/MainWindowTimelinePanel.cpp
# Sketch mode's list of the sketch's work steps in the timeline's place
# (mitcad#1750, after mitcad#1492's list of items), through the real UI on
# a design that mitcad-cli makes (tools/ui-scripts/sketch-item-list.json: a
# box, an empty Sketch2 on its top face, and Sketch3 saved without steps,
# with an inactive Horizontal):
# one Project of the face's outline, one Rectangle and one dimension show
# three cells, icons only; the Project cell's hover list lists its items, a
# row highlights its edge and a click selects it, and the Project cell is
# drawn selected with its icon in its own colors; a double-click on the
# dimension's cell opens its value editor; a refused Parallel puts the
# error badge on the Rectangle cell; a click on the Rectangle cell selects
# its items and Delete removes them and the cell; Sketch3 shows one cell
# per item, the inactive Horizontal's dimmed; a rectangular pattern's step
# opens Edit Pattern on a double-click and offers Edit Pattern and Free
# Pattern on a right-click, its original's step neither (mitcad#2089);
# an Equal Spacing step opens Edit Equal Spacing on a double-click and
# offers it on a right-click (mitcad#2099);
# Finish Sketch brings the
# timeline back; Sketch2 edited again keeps a cell per tool of its edit,
# and a line's cell comes back with Redo after Cancel Sketch (mitcad#4790).
# The steps are tools/ui-scripts/sketch-item-list.mitcad-ui,
# run in the Docked layout and in the Floating one, where the hover list
# is over the message band's card and its low rows take the pointer
# (mitcad#1763). In both the list's icons are in the middle of the bar it
# is in (mitcad#1760): equal room above and below within 1 px. The
# Floating card is a row of cells high in sketch mode; the Docked panel
# keeps the timeline's height, and the view never changes its size.
# Then tools/ui-scripts/sketch-item-list-reach-docked.mitcad-ui (Docked)
# and sketch-item-list-reach.mitcad-ui (Floating) on
# tools/ui-scripts/sketch-item-list-reach.json, a sketch of 39 steps in a
# 900 px wide window (mitcad#5801, GitHub mitcad/Mitcad#1820): a step's
# list opens right above its cell, over the Browser for a cell beneath it;
# the pointer goes straight up through the gap, rests there longer than
# the list's wait and goes on into the list, which stays its cell's, and
# its row highlights and selects that item; beside the gap the list goes,
# and the next cell opens its own; at the strip's ends, with the Browser
# docked on the right, and with the steps above the timeline. In the
# Floating run also with the Timeline in Separate Window (mitcad#5878): the
# list a tool window over the design window, right above its cell in the
# Timeline's own window, reached the same way through the gap, its row
# highlighted and selected (the driver's pointer-window). Every list's
# logged place, in all the runs: over the whole of its cell, 4 px above
# (or below) it, and within the room it may take.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-item-list-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-item-list.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# The driver's own tick (mitcad#5994); the scripts' sleeps are the
# "longer than the list's wait" windows and stay.
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/sketch-item-list.json" --save "$work/items.mitcad" || exit 1
"$cli" run "$here/ui-scripts/sketch-item-list-reach.json" --save "$work/reach.mitcad" || exit 1
ui_start_display

# The bar's places (mitcad#1760), from "Sketch steps bar at x,y wxh" and the
# "Sketch step <key> icon at x,y wxh" lines after it: each icon in the
# bar's middle (equal room above and below within 1 px), and the bar no
# more than $2 px taller than an icon: Floating 14 (the cell's 3 px around
# the icon and the card's 4 px margins: a row of cells), Docked 24 (the
# timeline's panel: its marker's band and the panel's 6 px margins too).
check_bar() {
  local verdict
  verdict=$(awk '
    /^Sketch steps bar at / { split($5, at, ","); split($6, size, "x"); top = at[2]; high = size[2]; bar = 1; next }
    bar && /^Sketch step [^ ]+ icon at / {
      split($6, at, ","); split($7, size, "x");
      above = at[2] - top; below = top + high - at[2] - size[2];
      if (above - below > 1 || below - above > 1) { print "icon " $3 " off the middle: " above " px above, " below " below"; bad = 1 }
      if (high - size[2] > most) { print "bar " high " px high for a " size[2] " px icon"; bad = 1 }
      icons++
    }
    END { if (!icons) print "no icon places logged"; else if (!bad) print "ok" }' most="$2" "$UI_LOG")
  [ "$verdict" = ok ] || ui_fail "$1: $verdict"
  echo "ok   $1: the icons in the middle of the bar, at most $2 px taller than they are"
}

# The view's size: the same all along, in sketch mode too (a view that
# changed its height for a sketch drew the design at another size after it).
check_view() {
  local areas
  areas=$(grep '^View area ' "$UI_LOG" | LC_ALL=C sort -u)
  [ -n "$areas" ] && [ "$(echo "$areas" | wc -l)" = 1 ] || ui_fail "$1: the view changed its size: $areas"
  echo "ok   $1: the view kept its size"
}

# Each hover list's place (mitcad#5801), from "Sketch step <key> hover list
# at x,y wxh, above|below its cell at x,y wxh, within x,y wxh": over the
# whole width of its cell (the pointer goes straight up or down into it),
# 4 px from it on its side, and inside the room it may take.
check_lists() {
  local verdict
  verdict=$(awk '
    / hover list at .* its cell at .* within / {
      split($7, l, ","); split($8, ls, "x"); split($13, c, ","); split($14, cs, "x")
      split($16, r, ","); split($17, rs, "x")
      lw = ls[1] + 0; lh = ls[2] + 0; cw = cs[1] + 0; ch = cs[2] + 0; rw = rs[1] + 0; rh = rs[2] + 0
      gap = $9 == "above" ? c[2] - (l[2] + lh) : l[2] - (c[2] + ch)
      if (l[1] > c[1] || l[1] + lw < c[1] + cw) { print $3 ": the list not over the whole cell: " $0; bad = 1 }
      if (gap < 0 || gap > 4) { print $3 ": " gap " px between the cell and the list: " $0; bad = 1 }
      if (l[1] < r[1] || l[2] < r[2] || l[1] + lw > r[1] + rw || l[2] + lh > r[2] + rh) {
        print $3 ": the list out of its room: " $0; bad = 1
      }
      lists++
    }
    END { if (!lists) print "no hover list places logged"; else if (!bad) print "ok" }' "$UI_LOG")
  [ "$verdict" = ok ] || ui_fail "$1: $verdict"
  echo "ok   $1: each hover list over the whole of its cell, right beside it, in its room"
}

# run_app <chrome> <script> [design]: the app in that layout through the
# script, on the design (items.mitcad by default).
run_app() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2
  ui_start_app --ui=qt --no-mcp --chrome=$1 --open "$work/${3:-items.mitcad}"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch step list driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
}

# The whole script in each layout (mitcad#1763: in the Floating one too);
# the bar at most this many px taller than an icon (mitcad#1760): the
# Floating card a row of cells and its margins, the Docked panel the
# timeline's height.
declare -A limit=([docked]=24 [floating]=14)
for chrome in docked floating; do
  ui_layout_pass "$chrome" || continue
  run_app $chrome sketch-item-list.mitcad-ui
  ui_expect_log "Sketch item list in the timeline's place" "$chrome: the step list in the timeline's place in sketch mode"
  ui_expect_log ' project x' "$chrome: the face projected as one Project step"
  ui_expect_log ' rectangle x' "$chrome: the rectangle as one step"
  ui_expect_log ' add_dimension x1' "$chrome: the dimension as one step"
  ui_expect_log ' hover list: Project: ' "$chrome: the Project step's hover list"
  ui_expect_log ' hovered' "$chrome: the hover list's rows under the pointer"
  ui_expect_log ' clicked' "$chrome: an item selected from its row"
  ui_expect_log ' drawn: selected, icon normal' "$chrome: a selected cell's icon in its own colors"
  ui_expect_log ' [error]' "$chrome: the conflict badge on its step"
  ui_expect_log 'Sketch steps: p1 point, p2 point, c3 line, k4 horizontal inactive' \
    "$chrome: a sketch without steps: one cell per item"
  ui_expect_log 'Sketch step k4 drawn: dimmed, icon disabled' "$chrome: an inactive item's cell dimmed"
  ui_expect_log 'double-clicked: pattern' "$chrome: a pattern's step opens Edit Pattern"
  ui_expect_log 'menu: Edit Pattern | Free Pattern' "$chrome: a pattern's step's menu"
  ui_expect_log 'Freed pattern k' "$chrome: Free Pattern from the step's menu"
  ui_expect_log 'double-clicked: equal spacing' "$chrome: an Equal Spacing step opens Edit Equal Spacing"
  ui_expect_log 'Edited equal spacing k' "$chrome: the spacing edited from its step"
  ui_expect_log 'menu: Edit Equal Spacing' "$chrome: an Equal Spacing step's menu"
  ui_expect_log 'double-clicked: nothing' "$chrome: the original's step opens nothing"
  ui_expect_log 'Timeline back in its place' "$chrome: the timeline back after the sketch"
  ui_expect_log 'Redo: Edit Sketch2' "$chrome: Cancel Sketch's edit back with Redo, its steps kept (mitcad#4790)"
  ui_expect_log 'TestDriver: done' "$chrome: the steps listed, hovered, selected, deleted and edited"
  check_bar $chrome "${limit[$chrome]}"
  check_view $chrome
  check_lists $chrome
done

# A step's list reached straight from its cell (mitcad#5801): the Docked
# layout with its Browser on the left (the reported case) and on the
# right, and the Floating one; both Sketch steps settings.
declare -A reach=([docked]=sketch-item-list-reach-docked.mitcad-ui [floating]=sketch-item-list-reach.mitcad-ui)
for chrome in docked floating; do
  ui_layout_pass "$chrome" || continue
  run_app $chrome "${reach[$chrome]}" reach.mitcad
  ui_expect_log 's5 add_constraint x1, s6 add_dimension x1' "$chrome: the Coincident and the Sketch Dimension as steps of their own"
  ui_expect_log 'Sketch step s5 hover list gap at ' "$chrome: the gap between the Coincident's cell and its list"
  ui_expect_log 'Sketch step item k111 clicked' "$chrome: the Coincident selected from its row, reached through the gap"
  ui_expect_log 'Sketch step s6 hover list: ' "$chrome: the next cell's own list"
  ui_expect_log 'Sketch steps of Sketch1 above the timeline (over the view)' "$chrome: the steps above the timeline"
  if [ "$chrome" = floating ]; then
    # Timeline in Separate Window (mitcad#5878).
    ui_expect_log 'Timeline in its own window: ' "$chrome: the steps in the Timeline's own window"
    ui_expect_log 'TestDriver: pointer window timelineWindow' "$chrome: the pointer in the Timeline's own window"
    ui_expect_log 'Timeline back in the design window' "$chrome: the Timeline back in the design window"
  fi
  ui_expect_log 'TestDriver: done' "$chrome: every list reached straight from its cell"
  check_lists "$chrome reach"
done
ui_finish 'UI sketch step list'
