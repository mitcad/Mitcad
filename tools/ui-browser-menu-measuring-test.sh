#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/framework/DocumentSession.cpp app/framework/SelectionCardReads.cpp
# check-all sources: app/framework/MenuFill.cpp app/browser/BrowserController.cpp
# check-all sources: app/browser/BrowserAppearanceMenu.cpp app/browser/BrowserMaterialMenu.cpp tools/cli
# check-all sources: tools/ui-scripts/browser-menu-measuring.mitcad-ui
# The Browser's menus while the selection card measures a body (mitcad#7910,
# GitHub mitcad/Mitcad#2102: each menu waited over 4 s for a measurement
# that then began again). Every measurement takes 6 s here (the test delay
# of the job `selection card`, which ends at a cancel as the geometry's own
# work does: geometry.analysis, core's bridge test). While it runs:
#   1. the body's menu, its Appearance and its Material open and fill;
#      then the card shows the body's Area and Volume;
#   2. two bodies picked one right after the other: the second one's values;
#   3. Ctrl+Z, which gives the body its earlier length: at once, and the
#      card shows the values of the body as it is then, never those before.
# Prints how long each measurement took to stop.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-browser-menu-measuring-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# (In the test's own configuration folder, which ui_cleanup takes away.)
work=$UI_CONFIG/browser-menu-measuring
mkdir -p "$work" || exit 2
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/browser-menu-measuring.mitcad-ui
export MITCAD_TEST_RECOMPUTE_DELAY_MS='selection card=6000'

cat > "$work/boxes.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-75, -10],
    "length": 40, "width": 20, "height": 20, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, -10],
    "length": 30, "width": 20, "height": 20, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [45, -10],
    "length": 20, "width": 20, "height": 20, "operation": "new_body"}}
]
EOF
"$cli" run "$work/boxes.json" --save "$work/boxes.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli'; }

# still_measuring "what": it came before the body was measured. (The clicks
# and keys here go straight to the window: ui_step would wait for the
# measurement first.)
still_measuring() {
  ui_expect_none 'Selection card reads done' "$1, while the body is measured"
}

ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/boxes.mitcad"
# (The input script's step that waits for the undo below.)
ui_expect_log "wait-log 'Undo: ' 90" 'Body1 is 60 mm long'
ui_expect_log 'Browser Root/Bodies/Body3 at' 'the Browser lists the bodies'

echo '--- The menus while a body is measured'
ui_mark
ui_click_logged 'Browser Root/Bodies/Body1'
ui_expect_new 'Computing selection card started' 'the card measures Body1'
ui_click_logged 'Browser Root/Bodies/Body1' 3
ui_expect_new 'Context menu: ' "the body's menu opened"
still_measuring 'the menu'
ui_menu_choose 'Appearance'
ui_expect_new 'Context menu Appearance: Steel - Satin | ' 'Appearance is filled'
ui_expect_new 'Context menu Appearance checked: Steel - Satin' 'what the body shows is checked'
still_measuring 'Appearance'
ui_key Escape
ui_key Escape
ui_click_logged 'Browser Root/Bodies/Body1' 3
ui_menu_choose 'Material'
ui_expect_new 'Context menu Material: ' 'Material is filled'
still_measuring 'Material'
ui_key Escape
ui_key Escape
ui_expect_new 'Idle card measurements: Area: 5600 mm² | Volume: 24000 mm³' "then the card shows Body1's values" 20

echo '--- One body after the other'
ui_mark
ui_click_logged 'Browser Root/Bodies/Body2'
ui_expect_new 'Computing selection card started' 'the card measures Body2'
ui_click_logged 'Browser Root/Bodies/Body3'
ui_expect_new 'Selected: 1 body [body F3.b0' 'Body3 is selected'
still_measuring 'the second pick'
ui_expect_new 'Idle card measurements: Area: 2400 mm² | Volume: 8000 mm³' "the card shows Body3's values" 20
ui_expect_none 'Area: 3200 mm²' "never Body2's"

echo '--- The body edited while it is measured'
ui_mark
ui_click_logged 'Browser Root/Bodies/Body1'
ui_expect_new 'Computing selection card started' 'the card measures Body1'
ui_key ctrl+z
ui_expect_new 'Undo: ' 'Ctrl+Z gives Body1 its earlier length'
still_measuring 'the undo'
ui_expect_new 'Idle card measurements: Area: 4000 mm² | Volume: 16000 mm³' "the card shows Body1's values as it is now" 20
ui_expect_none 'Area: 5600 mm²' 'never those before the undo'

# How long each measurement ran on once it was to give way: far below the
# 6 s of a whole one.
awk '
  /Computing selection card: gives way after [0-9]+ ms/ {
    match($0, /after [0-9]+/)
    from = substr($0, RSTART + 6, RLENGTH - 6)
    next
  }
  /Computing selection card (done in|cancelled after) [0-9]+ ms/ && from != "" {
    match($0, /(in|after) [0-9]+ ms/)
    split(substr($0, RSTART, RLENGTH), part, " ")
    took = part[2] - from
    from = ""
    n++
    printf "timing: a measurement gave way in %d ms\n", took
    if (took > 3000) late = 1
  }
  END { exit late || n < 3 }' "$UI_LOG" || ui_fail 'a measurement held up what came after it (or none gave way)'
echo 'ok   each measurement gave way at once'

for _ in $(seq 1 300); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the input script timed out'
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the input script ended'
ui_finish "UI Browser menus while the selection card measures"
