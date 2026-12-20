#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchPalette.cpp app/sketch/SketchPalette.hpp app/sketch/PaletteSections.cpp
# check-all sources: app/sketch/PaletteSections.hpp app/MainWindow.cpp app/framework/FloatingLayout.cpp
# check-all sources: core/sketch tools/cli
# The Sketch Palette's folding section headings in the Floating layout
# (mitcad#5526), through the real UI, in the window size of the report
# (1480 x 766), where the Command card starts below the orientation cube
# and its palette scrolls (mitcad#2872):
#   - The sketch opens: Settings, Create, Modify and Constraints have their
#     headings, all shown (the lower ones may be scrolled out of sight);
#     the card's height, whether the palette scrolls and how many tools
#     are in sight are logged.
#   - A click on Settings' heading folds it: its rows are out of sight,
#     the card is no taller than before, Create's heading comes into sight
#     and more tools (Create, Modify, Constraints) are in sight than
#     before; where the folded palette fits its view, every tool is. A
#     second click unfolds it, a third folds it again.
#   - Finished and edited again (the next sketch): Settings is still folded;
#     after a restart too. Unfolded at the end, as at first.
#   - Finish Sketch and Cancel Sketch stay below the palette's view, 12 px
#     apart.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-palette-fold-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-sketch-palette-fold.XXXXXX)
FILE=$WORK/sketch.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# card_height: the Command card's height in the last Floating cards line.
card_height() {
  grep -E '^Floating cards: ' "$UI_LOG" | tail -n 1 | grep -oE 'commandDock [0-9]+,[0-9]+ [0-9]+x[0-9]+' |
    sed 's/.*x//'
}

# palette_fit description: the palette's hint and its view since the mark
# (waiting for them); sets FIT to "fits" when the hint's height is within
# the view's (no scroll bar), else "scrolls".
palette_fit() {
  local size="" view="" hint vh
  for _ in $(seq 1 40); do
    size=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E '^Palette size ' | tail -n 1)
    view=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E '^Palette view at ' | tail -n 1)
    [ -n "$size" ] && [ -n "$view" ] && break
    sleep 0.2
  done
  [ -n "$size" ] && [ -n "$view" ] || ui_fail "$1: no Palette size and Palette view lines since the mark"
  echo "     $size"
  echo "     $view"
  # "Palette size WxH, hint WxH, minimum hint WxH"; "Palette view at X,Y size WxH".
  hint=$(sed -n 's/.*, hint [0-9]*x\([0-9]*\),.*/\1/p' <<< "$size")
  vh=$(sed -n 's/.* size [0-9]*x\([0-9]*\)$/\1/p' <<< "$view")
  [ -n "$hint" ] && [ -n "$vh" ] || ui_fail "$1: unreadable palette lines"
  if [ "$hint" -le "$vh" ]; then FIT=fits; else FIT=scrolls; fi
}

# heading_state title: shown or folded, from the last "Palette heading" line.
heading_state() {
  grep -E "^Palette heading $1 at " "$UI_LOG" | tail -n 1 | sed -n 's/.*(\([a-z]*\))$/\1/p'
}

# expect_heading title state description: the heading logged since the
# mark in that state.
expect_heading() {
  local line=""
  for _ in $(seq 1 40); do
    line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E "^Palette heading $1 at " | tail -n 1)
    [ -n "$line" ] && break
    sleep 0.2
  done
  [ -n "$line" ] || ui_fail "$3: no 'Palette heading $1' line since the mark"
  echo "     $line"
  [ "$(heading_state "$1")" = "$2" ] || ui_fail "$3: $1 is not $2"
  echo "ok   $3"
}

# expect_heading_logged title description: the heading logged since the
# mark, shown in sight or scrolled out of sight (the report's short card,
# where the palette has scrolled the lower headings away).
expect_heading_logged() {
  local line=""
  for _ in $(seq 1 40); do
    line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E "^Palette heading $1 (at [0-9]+,[0-9]+ \(shown\)|out of sight)$" |
      tail -n 1)
    [ -n "$line" ] && break
    sleep 0.2
  done
  [ -n "$line" ] || ui_fail "$2: no 'Palette heading $1' line since the mark"
  echo "     $line"
  echo "ok   $2"
}

# tools_in_sight: how many tool buttons (Create, Modify, Constraints) were
# logged with a place since the mark.
tools_in_sight() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E '^Palette palette(_|Create_|Family_)[^ ]* at ' |
    sed 's/ at .*//' | sort -u | grep -c . || true
}

# open_sketch description: Sketch1 edited, the palette laid out at 1480 x 766.
open_sketch() {
  ui_mark
  ui_double_click_expect "Timeline Sketch1" "Editing sketch F1 (Sketch1)" "$1: Sketch1 is edited"
  ui_expect_new "Palette size " "$1: the palette's rows are logged"
  ui_sync
}

# window_1480: the report's window size.
window_1480() {
  ui_step "fit (F6)"                       ui_key F6
  ui_expect_log "Timeline Sketch1 at" "the timeline is logged"
  ui_mark
  ui_step "the window 1480 x 766"          xdotool windowsize "$UI_WINDOW" $((1480 * UI_SCALE)) $((766 * UI_SCALE))
  ui_expect_new "Floating cards: window 1480x766" "the window is 1480 x 766 in the Floating layout"
}

ui_start_display
ui_start_app --chrome=floating --open "$FILE"
window_1480

echo "--- The headings as the sketch opens"
open_sketch "first"
expect_heading Settings shown "Settings has a folding heading, shown"
# Below Settings the palette may have scrolled the headings away (the
# report: the palette scrolls under the cube); each is logged either way.
for title in Create Modify Constraints; do
  expect_heading_logged "$title" "$title has a folding heading"
done
open_height=$(card_height)
[ -n "$open_height" ] || ui_fail "no command card in the Floating cards line"
palette_fit "all sections shown"
open_tools=$(tools_in_sight)
echo "     Command card height $open_height, all sections shown: the palette $FIT, $open_tools tools in sight"

echo "--- Settings folded"
ui_mark
ui_step "click the Settings heading"     ui_click_logged "Palette heading Settings"
ui_expect_new "Palette section Settings folded" "Settings folds"
ui_sync
expect_heading Settings folded "the Settings heading is folded"
ui_expect_new "Palette paletteGrid out of sight" "Settings' rows are out of sight"
palette_fit "Settings folded"
ui_sync
folded_height=$(card_height)
echo "     Command card height $folded_height, Settings folded: the palette $FIT"
[ "$folded_height" -le "$open_height" ] ||
  ui_fail "the card grew when Settings folded ($open_height -> $folded_height)"
echo "ok   the card is no taller with Settings folded"
# The fold moves the tools up: Create's heading follows Settings' folded
# one in sight, and more tool buttons are in sight than before the fold.
expect_heading Create shown "Create's heading is in sight below the folded Settings"
folded_tools=$(tools_in_sight)
echo "     tools in sight: $open_tools with Settings shown, $folded_tools with Settings folded"
[ "$folded_tools" -gt "$open_tools" ] ||
  ui_fail "folding Settings brought no more tools into sight ($open_tools -> $folded_tools)"
echo "ok   folding Settings brings more tools into sight"
# Where the folded palette's height fits the room under the cube, every
# tool shows without the scroll bar; in a shorter room the lowest still
# scroll (logged above with the palette's fit).
if [ "$FIT" = fits ]; then
  hidden=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E '^Palette palette(_|Create_|Family_)[^ ]* out of sight$' |
    sort -u || true)
  [ -z "$hidden" ] || ui_fail "the folded palette fits but tools are out of sight: $(tr '\n' ' ' <<< "$hidden")"
  echo "ok   the folded palette fits: every tool shows without scrolling"
fi

echo "--- Unfolded and folded again"
ui_mark
ui_step "click the Settings heading"     ui_click_logged "Palette heading Settings"
ui_expect_new "Palette section Settings shown" "Settings unfolds"
ui_sync
expect_heading Settings shown "the Settings heading is shown"
ui_sync
shown_height=$(card_height)
echo "     Command card height $shown_height, Settings shown again"
[ "$shown_height" -ge "$folded_height" ] ||
  ui_fail "the card got shorter when Settings unfolded ($folded_height -> $shown_height)"
ui_mark
ui_step "click the Settings heading"     ui_click_logged "Palette heading Settings"
ui_expect_new "Palette section Settings folded" "Settings folds again"
ui_sync

echo "--- The next sketch"
ui_mark
ui_step "finish the sketch"              ui_click_logged "Palette Finish Sketch"
ui_expect_new "Sketch finished" "the sketch is finished"
open_sketch "the next sketch"
expect_heading Settings folded "Settings is still folded in the next sketch"
expect_heading Create shown "Create is still shown"
ui_expect_log "Sketch footer palette gap 12" "Finish Sketch and Cancel Sketch keep 12 px apart"

echo "--- After a restart"
ui_stop_app
ui_start_app --chrome=floating --open "$FILE"
window_1480
open_sketch "after a restart"
expect_heading Settings folded "Settings is still folded after a restart"
ui_mark
ui_step "click the Settings heading"     ui_click_logged "Palette heading Settings"
ui_expect_new "Palette section Settings shown" "Settings unfolds after the restart"
ui_sync
expect_heading Settings shown "Settings is shown again"

ui_finish "UI Sketch Palette folding headings"
