#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser app/framework tools/cli
# The Browser's scroll bar in a low Floating window (mitcad#5571), through
# the real UI, on a plate with 30 sketches more (its rows overflow with
# Sketches open):
#   - The Browser on its card (Card background), the window 900 x 640:
#     Sketches opened, the rows scroll, and the vertical scroll bar lies
#     inside the Browser card's rectangle, at its right side.
#   - Preferences > Browser and Timeline > Browser background: Rows: the bar lies inside
#     the card's rectangle at its left side, left of the rows (mitcad#425).
# That neither paints a track (the card's material, or a box of it of its
# own with Rows) is checked by the unit test card_scroll_bar.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-card-scroll-bar-test.sh [card.png [rows.png]]

source "$(dirname "$0")/ui-test-lib.sh"

CARD_SHOT=${1:-}
ROWS_SHOT=${2:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-card-scroll-bar.XXXXXX)
FILE=$WORK/plate.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# A 100 x 100 x 10 mm plate (Body1, F2.b0) and 30 empty sketches more.
{
  cat << 'JSON'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [-50, -50], "width": 100, "height": 100},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}
JSON
  for _ in $(seq 1 30); do echo '  , {"cmd": "sketch.create"}'; done
  echo ']'
} > "$WORK/plate.json"
"$CLI" run "$WORK/plate.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# No Projects card: the Browser's card has the left column to itself. The
# Browser on its card (Rows is the default, mitcad#2144).
mkdir -p "$UI_CONFIG/Mitcad"
printf '[projects]\npanel=false\npanelTopBar=false\n[appearance]\nbrowserBackground=card\n' \
  > "$UI_CONFIG/Mitcad/Mitcad.conf"

# card_rect name: "x y width height" of the card in the last "Floating
# cards:" line (window coordinates).
card_rect() {
  grep '^Floating cards: ' "$UI_LOG" | tail -1 | tr ';' '\n' | sed 's/^ *//' | grep "^$1 " |
    sed -n 's/^[^ ]* \(-\{0,1\}[0-9]*\),\(-\{0,1\}[0-9]*\) \([0-9]*\)x\([0-9]*\)$/\1 \2 \3 \4/p'
}

# logged_place "text": "x y" of the last "<text> at x,y" (window
# coordinates), nothing when the last line about it says it is out of sight.
logged_place() {
  grep -E "^$1 (at [0-9]+,[0-9]+|out of sight)$" "$UI_LOG" | tail -1 |
    sed -n 's/^.* at \([0-9]*\),\([0-9]*\)$/\1 \2/p'
}

# scroll_range: the rows' last logged vertical scroll range.
scroll_range() { grep -o '^Browser scroll range [0-9]*$' "$UI_LOG" | tail -1 | grep -o '[0-9]*$'; }

# arrow "path": a click on the row's disclosure arrow.
arrow() {
  local at
  at=$(ui_logged_at "Browser arrow $1") || exit 1
  ui_apart $at
  xdotool mousemove $at click 1
}

# set_background card|rows Up|Down: Preferences > Browser and Timeline, the
# Browser background one entry up or down (Alt+B), OK.
set_background() {
  ui_mark
  ui_step "Preferences: Browser and Timeline (search)" ui_command "Preferences: Browser and Timeline"
  ui_expect_new "Preferences browser background at" "Browser and Timeline has the Browser background"
  ui_focus_dialog '^Preferences$'
  ui_step "Browser background: $1"         ui_key alt+b "$2"
  ui_step "OK"                             ui_key Return
  ui_focus_main
  ui_expect_new "Preferences: browser background $1" "the choice is saved"
  ui_expect_new "Browser background: $1" "the Browser follows at once"
}

# bar_in_card left|right: waits until the rows scroll and the Browser's
# vertical scroll bar (its middle, as logged) lies inside the Browser card's
# rectangle, within 30 px of its left or right edge.
bar_in_card() {
  local x y w h bx by
  for _ in $(seq 1 25); do
    ui_sync
    read -r x y w h <<< "$(card_rect browserDock)"
    read -r bx by <<< "$(logged_place "Browser scroll bar")"
    if [ -n "$h" ] && [ -n "$by" ] && [ "$(scroll_range)" -gt 0 ] 2> /dev/null &&
      [ "$bx" -ge "$x" ] && [ "$bx" -lt $((x + w)) ] && [ "$by" -ge "$y" ] && [ "$by" -lt $((y + h)) ]; then
      if { [ "$1" = right ] && [ "$bx" -ge $((x + w - 30)) ]; } || { [ "$1" = left ] && [ "$bx" -lt $((x + 30)) ]; }; then
        echo "ok   the scroll bar at $bx,$by, inside the card ($x,$y ${w}x$h) at its $1 side"
        return 0
      fi
    fi
    sleep 0.2
  done
  ui_fail "the scroll bar (at '$bx,$by', scroll range '$(scroll_range)') is not inside the Browser card ($x,$y ${w}x$h) at its $1 side"
}

ui_start_display
# The default layout: Floating (mitcad#429).
UI_DEFAULT_CHROME=1 ui_start_app --open "$FILE"
ui_expect_log "Chrome: floating (the platform's default)" "Floating by default"
ui_expect_log "Opened $FILE" "the plate is open"
ui_expect_log "Browser background: card" "the Browser starts on its card (the setting)"

echo "--- A low window"
ui_step "a low window"                   xdotool windowsize "$UI_WINDOW" 900 640
eval "$(xdotool getwindowgeometry --shell "$UI_WINDOW")"
for _ in $(seq 1 25); do
  grep -q '^Floating cards: window 900x640,' "$UI_LOG" && break
  sleep 0.2
done
grep -q '^Floating cards: window 900x640,' "$UI_LOG" || ui_fail "the cards are not laid out in the 900 x 640 window"
echo "ok   the cards laid out in the 900 x 640 window"

echo "--- Card: the scroll bar at the card's right side"
ui_place_valid "Browser Root/Sketches/Sketch1" || {
  ui_mark
  ui_step "open Sketches"                arrow "Root/Sketches"
  ui_expect_new "Browser Root/Sketches/Sketch1 at" "the sketches in sight"
}
bar_in_card right
[ -n "$CARD_SHOT" ] && ui_capture "$CARD_SHOT"

echo "--- Rows: the scroll bar at the card's left side, left of the rows (mitcad#425)"
set_background rows Down
bar_in_card left
read -r SX _ <<< "$(logged_place "Browser scroll bar")"
read -r RX _ <<< "$(logged_place "Browser Root")"
if [ -z "$RX" ] || [ "$SX" -ge "$RX" ]; then
  ui_fail "the scroll bar at x $SX is not left of the rows (Root at '$RX')"
fi
echo "ok   the scroll bar ($SX) left of the rows (Root's name at $RX)"
[ -n "$ROWS_SHOT" ] && ui_capture "$ROWS_SHOT"

ui_finish "the Browser's scroll bar inside its card in a low Floating window"
