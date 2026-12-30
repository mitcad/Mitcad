#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSession.hpp app/MainWindow.cpp
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/framework/Appearances.cpp
# check-all sources: core/model/src/document/kept_looks.rs core/model/src/features/kept_faces.rs tools/cli
# Combine's Keep Appearances with a textured look from a body the view does
# not show (mitcad#5909, follow-up of mitcad#5876), through the real UI: a
# white 40 x 40 x 20 block (Box1, F1.b0) and a cherry wood 30 x 30 x 30
# block (Box2, F2.b0) over one of its corners, Box2 hidden, then Combine1
# (F3): Cut, Box2 cut out of Box1 with Keep Appearances, which consumes
# Box2. No body the view shows has the wood's look, so the preview gets it
# from the model, and its texture images only through
# CommandHost::resolveTextures; without that the preview's faces show the
# wood's colour, untextured, and the test fails.
#   - Opened: the result shows the faces Box2 left in Box1 in the wood,
#     textured ("View face looks: F1.b0 wood_cherry N textured").
#   - Edit Feature: the timeline rolls back to before Combine1, which shows
#     Box1 alone (Box2 hidden); the preview's face looks are textured and
#     exactly the result's line.
#   - OK: the result shows the same faces in the same look again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-combine-keep-appearances-hidden-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

command -v jq > /dev/null || { echo "jq is required"; exit 2; }
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-combine-keep-appearances-hidden.XXXXXX") || exit 2
FILE=$WORK/blocks.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# new_lines: the log since the last ui_mark.
new_lines() { tail -n +$((UI_MARK + 1)) "$UI_LOG"; }

# last_new prefix: the last line since the last ui_mark that has the prefix,
# without it.
last_new() { new_lines | sed -n "s/^.*$1: //p" | tail -1; }

KEEP='[.. | objects | select(.type? == "combine") | .keep_appearances]'

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 40, "width": 40, "height": 20, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [25, 25],
    "length": 30, "width": 30, "height": 30, "operation": "new_body"}},
  {"cmd": "set_body_appearance", "uid": "F1.b0", "appearance": "paint_white"},
  {"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "wood_cherry"},
  {"cmd": "set_body_visible", "uid": "F2.b0", "visible": false},
  {"cmd": "add_feature", "def": {"type": "combine", "target": "F1.b0", "tools": ["F2.b0"],
    "operation": "cut", "keep_appearances": true}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
actual=$(jq -c "$KEEP" "$FILE") || ui_fail "cannot read $FILE"
[ "$actual" = '[true]' ] || ui_fail "the design's Combine keeps '$actual', expected Keep Appearances on"

ui_start_display
ui_start_app --open "$FILE"
ui_expect_log "Opened $FILE" "the blocks opened"
ui_step "top view (search)"              ui_command "Top View"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Body F1.b0 at " "the cut block shown"
ui_sync
grep -qF "Body F2.b0 at " "$UI_LOG" && ui_fail "the wood block is shown; it was hidden and consumed"
grep -q "View textured body F2.b0" "$UI_LOG" && ui_fail "the view loaded the wood block's texture; it shows no such body"
echo "ok   the wood block is not shown"
ui_expect_log "View face looks: F1.b0 wood_cherry " "the result gives the tool's faces the wood"
result=$(sed -n 's/^.*View face looks: //p' "$UI_LOG" | tail -1)
[[ $result =~ ^F1\.b0\ wood_cherry\ [1-9][0-9]*\ textured$ ]] ||
  ui_fail "the result's face looks are '$result', expected the wood, textured, on the faces the tool left"
echo "ok   the result: $result"

echo "--- Edit Feature: rolled back, the tool hidden, the preview textured"
ui_mark
ui_step "double-click Combine1"          ui_double_click_logged "Timeline Combine1"
ui_expect_new "Editing F3 with Combine" "editing the combine"
checks=$(last_new "Panel Combine checks")
[[ ", $checks," == *", keep_appearances=on,"* ]] ||
  ui_fail "the panel's checks are '$checks', expected Keep Appearances on"
echo "ok   the panel shows Keep Appearances checked"
# Rolled back to before Combine1: the white block without the wood's faces,
# the wood block hidden (shown, its texture would be known to the preview).
ui_expect_new "View face looks: none" "the timeline rolled back to before Combine1"
# (No pipeline into grep -q under pipefail: ui_expect_new.)
if grep -qE "Bodies shown: .*F2\.b0|Body F2\.b0 at |View textured body F2\.b0" < <(new_lines); then
  ui_fail "the wood block is shown while editing; it was hidden"
fi
echo "ok   the wood block stays hidden"
ui_expect_new "Preview face looks: F1.b0 wood_cherry " "the preview gives the tool's faces the wood"
ui_sync
previewed=$(last_new "Preview face looks")
[[ $previewed =~ ^F1\.b0\ wood_cherry\ [1-9][0-9]*\ textured$ ]] ||
  ui_fail "the preview's face looks are '$previewed', expected the wood, textured (its images found for a look no shown body has)"
[ "$previewed" = "$result" ] ||
  ui_fail "the preview's face looks are '$previewed', the result's '$result'"
echo "ok   previewed as the result: $previewed"

echo "--- OK: the result as before"
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "View face looks: $result" "the result shows the same faces in the same look as the preview"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

ui_finish "UI Combine Keep Appearances hidden tool"
