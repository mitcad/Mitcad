#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser app/MainWindowVisibility.cpp core/model/src/document/browser.rs tools/cli
# A Browser list longer than its panel, through the real UI, on a design
# mitcad-cli makes: 60 bodies and a plane below them.
#   - A pick in the view scrolls the tree to its row out of sight; Ctrl+click
#     on a row below, the first selected row scrolled away, keeps the scroll
#     position and both rows selected (mitcad#318).
#   - An eye swipe held below the rows scrolls them and hides the rows coming
#     under the pointer, one undo step (mitcad#5167).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-browser-long-list-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-browser-long-list.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

ui_start_display
echo "--- Ctrl+click in a long list keeps the scroll position (mitcad#318)"
# Body1..Body60 (F2..F61, all from Sketch1's rectangle) and Plane1 (F62)
# 60 mm above them: more rows than the browser shows at once, Plane1's at
# the bottom.
{
  echo '['
  echo '  {"cmd": "sketch.create"},'
  echo '  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},'
  for i in $(seq 1 60); do
    echo '  {"cmd": "add_feature", "def": {"type": "extrude",'
    echo '    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],'
    echo "    \"extent\": {\"type\": \"distance\", \"distance\": $((i % 10 + 1))}, \"operation\": \"new_body\"}},"
  done
  echo '  {"cmd": "add_feature", "def": {"type": "construction_plane",'
  echo '    "definition": {"type": "offset", "plane": "xy", "distance": 60}}}'
  echo ']'
} > "$WORK/many.json"
"$CLI" run "$WORK/many.json" --save "$WORK/many.mitcad" > "$WORK/cli-many.log" 2>&1 ||
  { cat "$WORK/cli-many.log"; ui_fail "mitcad-cli (many bodies)"; }
ui_start_app --open "$WORK/many.mitcad"
ui_step "fit (F6)"                       ui_key F6
# A tree longer than the browser opens folded below the root (mitcad#426):
# Construction, then Bodies are opened (Bodies' place stays where it is).
ui_expect_log "Browser opened folded: " "the long tree opened folded"
ui_sync
ui_step "open Construction"              ui_click_logged "Browser arrow Root/Construction"
ui_step "open Bodies"                    ui_click_logged "Browser arrow Root/Bodies"
ui_expect_log "Browser Root/Bodies/Body1 at" "the rows from the top"
# Plane1's pick place is logged once the camera rests in the laid-out view
# (one logged when the design opened, before the view had its size, is
# 0,0): the last one is a place in the view.
for _ in $(seq 1 50); do
  plane=$(grep -oE "^Datum F62 at [0-9]+,[0-9]+$" "$UI_LOG" | tail -1 | sed "s/.* at //")
  [ -n "$plane" ] && [ "$plane" != "0,0" ] && break
  sleep 0.2
done
[ -n "$plane" ] && [ "$plane" != "0,0" ] || ui_fail "Plane1's place in the view is not logged ('$plane')"
echo "ok   Plane1 in the view at $plane"
ui_place_valid "Browser Root/Construction/Plane1" && ui_fail "every row in sight: nothing to scroll"
echo "ok   Plane1's row is below the rows in sight"
# browser_scroll: where the rows are scrolled to now (BrowserPanel::logLayout).
browser_scroll() { grep -o '^Browser scroll [0-9]*$' "$UI_LOG" | tail -1 | grep -o '[0-9]*$'; }

# A pick in the view scrolls the tree to its row when none is in sight.
ui_mark
ui_step "pick Plane1 in the view"        ui_click_logged "Datum F62"
ui_expect_new "Selected: 1 plane [plane F62]" "Plane1 picked in the view"
ui_expect_new "Browser scrolled to Root/Construction/Plane1" "the tree scrolled to its row"
ui_expect_new "Browser Root/Construction/Plane1 at" "its row in sight"
ui_expect_new "Browser selected: Root/Construction/Plane1" "and selected"

# Body1 at the top, then Body60 below it with Ctrl, scrolled down between.
ui_browser_reveal "Browser Root/Bodies/Body1"
ui_mark
ui_step "click Body1"                    ui_click_logged "Browser Root/Bodies/Body1"
ui_expect_new "Selected: 1 body [body F2.b0]" "Body1 selected"
ui_browser_reveal "Browser Root/Bodies/Body60"
ui_place_valid "Browser Root/Bodies/Body60" || ui_fail "Body60's row cannot be scrolled into sight"
ui_place_valid "Browser Root/Bodies/Body1" && ui_fail "Body1's row is still in sight: scroll further"
before=$(browser_scroll)
[ -n "$before" ] && [ "$before" -gt 0 ] || ui_fail "the rows are not scrolled down ('$before')"
echo "ok   scrolled down to $before, Body1 out of sight"
read -r px py <<< "$(ui_logged_at "Browser Root/Bodies/Body60")"
ui_mark
ui_step "Ctrl+click Body60"              xdotool mousemove "$px" "$py" keydown ctrl click 1 keyup ctrl
ui_expect_new "Selected: 2 bodies" "two bodies selected"
ui_expect_new "body F2.b0" "Body1 still selected"
ui_expect_new "body F61.b0" "and Body60"
ui_expect_new "Browser selected: Root/Bodies/Body1, Root/Bodies/Body60" "both rows selected"
ui_sync
after=$(browser_scroll)
[ "$after" = "$before" ] || ui_fail "Ctrl+click scrolled the tree from $before to $after"
ui_expect_none "Browser scrolled to" "the tree scrolled to no row"
ui_place_valid "Browser Root/Bodies/Body60" || ui_fail "Body60's row left the sight"
echo "ok   the scroll position stays at $after"

echo "--- An eye swipe at the rows' bottom edge scrolls them (mitcad#5167)"
# The rows at their top, so that Body1's eye is clear of the top edge.
for _ in 1 2 3 4 5 6 7 8 9 10; do
  [ "$(browser_scroll)" = 0 ] && break
  ui_browser_wheel up
  ui_sync
done
[ "$(browser_scroll)" = 0 ] || ui_fail "the rows do not scroll back to the top"
read -r ex ey <<< "$(ui_logged_at "Browser eye Root/Bodies/Body1")"
read -r _ screen_height <<< "$(xdotool getdisplaygeometry)"
ui_mark
ui_apart "$ex" "$ey"
xdotool mousemove "$ex" "$ey" mousedown 1
for i in 1 2 3; do
  xdotool mousemove "$ex" $((ey + i * 8))
  sleep 0.08
done
# Held below the rows: they scroll a few steps, then the button goes up.
xdotool mousemove "$ex" $((screen_height - 2))
scrolled=0
for _ in $(seq 1 50); do
  ui_sync
  scrolled=$(browser_scroll)
  [ "${scrolled:-0}" -gt 3 ] && break
  sleep 0.1
done
xdotool mouseup 1
[ "${scrolled:-0}" -gt 3 ] || ui_fail "the rows did not scroll under the swipe ($scrolled)"
ui_expect_new "Eye swipe Root/Bodies/Body1: hidden " "the swipe ended"
line=$(grep "^Eye swipe Root/Bodies/Body1: hidden " "$UI_LOG" | tail -1)
count=$(sed -n 's/^Eye swipe Root\/Bodies\/Body1: hidden \([0-9]*\).*/\1/p' <<< "$line")
[ "${count:-0}" -ge 5 ] || ui_fail "the swipe hid too few rows: $line"
echo "ok   the rows scrolled to $scrolled and the swipe hid $count rows after Body1"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Hide " "the scrolled swipe is one undo step"
ui_expect_new "Bodies shown: F2.b0, F3.b0, F4.b0, F5.b0, F6.b0, F7.b0" "the bodies it hid shown again"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

ui_finish "UI Browser long list test"
