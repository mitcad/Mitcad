#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchPalette.cpp app/sketch/SketchPalette.hpp app/sketch/PaletteSections.cpp app/sketch/SketchController.cpp
# check-all sources: app/sketch/PaletteSections.hpp app/MainWindow.cpp app/framework/FloatingLayout.cpp
# check-all sources: core/sketch tools/cli
# The Sketch Palette's folding section headings in the Floating layout
# (mitcad#5526), through the real UI, in the window size of the report
# (1480 x 766), where the Command card starts below the orientation cube
# and its palette scrolls (mitcad#2872):
#   - The sketch opens: Settings, Show, Snap to (mitcad#5804), Create, Modify
#     and Constraints have their
#     headings, all shown (the lower ones may be scrolled out of sight);
#     the card's height, whether the palette scrolls and how many tools
#     are in sight are logged.
#   - A click on Settings' heading folds it: its rows are out of sight,
#     the card is no taller than before. Show and Snap to, between Settings
#     and Create, are folded too: Create's heading comes into sight and
#     more tools (Create, Modify, Constraints) are in sight than before;
#     where the folded palette fits its view, every tool is. A second
#     click on Settings unfolds it, a third folds it again.
#   - Finished and edited again (the next sketch): Settings, Show and Snap
#     to are still folded; after a restart too. Unfolded then (Snap to,
#     Show, Settings), as at first.
#   - Finish Sketch and Cancel Sketch stay below the palette's view, 12 px
#     apart.
#   - Show and Snap to (mitcad#5804), each a section of its own between
#     Settings and Create, open at first: Show's heading below Settings',
#     Snap to's below Show's; Show folded, its boxes (Dimensions, Bodies,
#     Above Sketch) are out of sight and Snap to's Grid still has a place;
#     Snap to folded, Grid is out of sight; each kept folded in the next
#     sketch (its own setting: sketchPalette/folded/show, …/snapTo), and
#     unfolded again. No palette row is cut.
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
ui_expect_new "Palette paletteConstruction out of sight" "Settings' rows are out of sight"
palette_fit "Settings folded"
ui_sync
folded_height=$(card_height)
echo "     Command card height $folded_height, Settings folded: the palette $FIT"
[ "$folded_height" -le "$open_height" ] ||
  ui_fail "the card grew when Settings folded ($open_height -> $folded_height)"
echo "ok   the card is no taller with Settings folded"
# Show and Snap to (mitcad#5804) sit between Settings and Create: their
# headings come next in sight, and folded too, the options are out of the
# way.
ui_mark
ui_step "click the Show heading"         ui_click_logged "Palette heading Show"
ui_expect_new "Palette section Show folded" "Show folds"
ui_sync
ui_mark
ui_step "click the Snap to heading"      ui_click_logged "Palette heading Snap to"
ui_expect_new "Palette section Snap to folded" "Snap to folds"
ui_sync
expect_heading Show folded "the Show heading is folded, in sight"
expect_heading "Snap to" folded "the Snap to heading is folded, in sight"
palette_fit "the option sections folded"
# The folds move the tools up: Create's heading follows Snap to's folded
# one in sight, and more tool buttons are in sight than with the option
# sections shown.
expect_heading Create shown "Create's heading is in sight below the folded option sections"
folded_tools=$(tools_in_sight)
echo "     tools in sight: $open_tools with the option sections shown, $folded_tools with them folded"
[ "$folded_tools" -gt "$open_tools" ] ||
  ui_fail "folding the option sections brought no more tools into sight ($open_tools -> $folded_tools)"
echo "ok   folding the option sections brings more tools into sight"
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
expect_heading Show folded "Show is still folded in the next sketch"
expect_heading "Snap to" folded "Snap to is still folded in the next sketch"
expect_heading Create shown "Create is still shown"
ui_expect_log "Sketch footer palette gap 12" "Finish Sketch and Cancel Sketch keep 12 px apart"

echo "--- After a restart"
ui_stop_app
ui_start_app --chrome=floating --open "$FILE"
window_1480
open_sketch "after a restart"
expect_heading Settings folded "Settings is still folded after a restart"
expect_heading Show folded "Show is still folded after a restart"
expect_heading "Snap to" folded "Snap to is still folded after a restart"
# Unfolded from the bottom up, so that each heading stays where it was
# logged: Snap to, Show, then Settings.
ui_mark
ui_step "click the Snap to heading"      ui_click_logged "Palette heading Snap to"
ui_expect_new "Palette section Snap to shown" "Snap to unfolds after the restart"
ui_sync
ui_mark
ui_step "click the Show heading"         ui_click_logged "Palette heading Show"
ui_expect_new "Palette section Show shown" "Show unfolds after the restart"
ui_sync
ui_mark
ui_step "click the Settings heading"     ui_click_logged "Palette heading Settings"
ui_expect_new "Palette section Settings shown" "Settings unfolds after the restart"
ui_sync
expect_heading Settings shown "Settings is shown again"

echo "--- Show and Snap to (mitcad#5804)"
ui_mark
ui_step "the window 1480 x 960"          xdotool windowsize "$UI_WINDOW" $((1480 * UI_SCALE)) $((960 * UI_SCALE))
ui_expect_new "Floating cards: window 1480x960" "a taller window, so that the option sections are in sight"
ui_sync
ui_mark
ui_step "click the Settings heading"     ui_click_logged "Palette heading Settings"
ui_expect_new "Palette section Settings folded" "Settings folds"
ui_mark
ui_step "click the Settings heading"     ui_click_logged "Palette heading Settings"
ui_expect_new "Palette section Settings shown" "and unfolds: the places are logged again"
expect_heading Show shown "Show has a folding heading, shown at first"
expect_heading "Snap to" shown "Snap to has a folding heading, shown at first"
settings_y=$(ui_logged_at "Palette heading Settings" | cut -d' ' -f2)
show_y=$(ui_logged_at "Palette heading Show" | cut -d' ' -f2)
snap_y=$(ui_logged_at "Palette heading Snap to" | cut -d' ' -f2)
echo "     headings at y: Settings $settings_y, Show $show_y, Snap to $snap_y"
[ "$settings_y" -lt "$show_y" ] && [ "$show_y" -lt "$snap_y" ] ||
  ui_fail "not Settings, Show, then Snap to from the top"
echo "ok   Settings, Show, then Snap to"
ui_expect_new "Palette rows cut: none" "no palette row is cut"
for box in paletteDimensions paletteAxes paletteConstraints palettePoints paletteProfiles paletteOpenEnds \
           paletteShowUnconstrained paletteShowBodies paletteShowAbove paletteGrid paletteExtensions paletteAlignment; do
  ui_expect_new "Palette $box at " "$box has a place"
done
ui_mark
ui_step "click the Show heading"         ui_click_logged "Palette heading Show"
ui_expect_new "Palette section Show folded" "Show folds"
ui_sync
for box in paletteDimensions paletteShowBodies paletteShowAbove; do
  ui_expect_new "Palette $box out of sight" "$box is folded away with Show"
done
ui_expect_new "Palette paletteGrid at " "Snap to's Grid still has a place"
expect_heading Show folded "the Show heading is folded"
ui_mark
ui_step "click the Snap to heading"      ui_click_logged "Palette heading Snap to"
ui_expect_new "Palette section Snap to folded" "Snap to folds"
ui_sync
ui_expect_new "Palette paletteGrid out of sight" "Grid is folded away with Snap to"
ui_mark
ui_step "finish the sketch"              ui_click_logged "Palette Finish Sketch"
ui_expect_new "Sketch finished" "the sketch is finished"
open_sketch "the next sketch"
expect_heading Show folded "Show is still folded in the next sketch"
expect_heading "Snap to" folded "Snap to is still folded in the next sketch"
expect_heading Settings shown "Settings is still shown"
ui_mark
ui_step "click the Show heading"         ui_click_logged "Palette heading Show"
ui_expect_new "Palette section Show shown" "Show unfolds"
ui_mark
ui_step "click the Snap to heading"      ui_click_logged "Palette heading Snap to"
ui_expect_new "Palette section Snap to shown" "Snap to unfolds"
ui_sync
ui_expect_new "Palette paletteShowBodies at " "Bodies has a place again"
ui_expect_new "Palette paletteGrid at " "Grid has a place again"

ui_finish "UI Sketch Palette folding headings"
