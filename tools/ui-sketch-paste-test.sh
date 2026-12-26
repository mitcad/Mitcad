#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp core/model-commands/src/document/sketch_paste.rs
# check-all sources: core/model/src/document/copy.rs core/model-api/src/sketch_paste.rs tools/cli
# Copy and Paste of a planar sketch as a sketch of its own (mitcad#2904,
# GitHub mitcad/Mitcad#798) through the real UI, on a design that
# mitcad-cli makes: Sketch1 (F1) 30 x 20 on XY with its two dimensions and
# Extrude1 (F2) 10 up, Body1 (F2.b0).
#   - The browser: Copy on Sketch1's row, then Paste on it: Sketch2 (F3), a
#     sketch of its own at the marker; one undo takes it back, one redo
#     brings it again.
#   - The timeline: Sketch2's item has Copy and Paste too; Redefine Sketch
#     Plane puts Sketch2 on Body1's top face (it comes after Extrude1),
#     while Sketch1 and Body1 stay as they were.
#   - Deleting Sketch2 leaves Sketch1 and Body1.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-paste-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-sketch-paste.XXXXXX")
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
FILE=$WORK/design.mitcad

R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
cat > "$WORK/model.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# The entries of the last "Context menu: ..." line since the mark, " | "
# around each.
menu_since() {
  printf '| %s |' "$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Context menu: " | tail -1 |
    sed "s/.*Context menu: //" | sed "s/…/.../g")"
}
has() {
  [[ $(menu_since) == *"| $1 |"* ]] || ui_fail "'$1' is not in the context menu: $(menu_since)"
  echo "ok   the context menu has $1"
}
lacks() {
  [[ $(menu_since) != *"| $1 |"* ]] || ui_fail "'$1' is in the context menu: $(menu_since)"
  echo "ok   the context menu has no $1"
}

ui_start_display
ui_start_app --open "$FILE"
ui_step "top view (search)"              ui_command "Top View"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Browser Root/Sketches/Sketch1 at" "the browser lists Sketch1"
ui_expect_log "Bodies shown: F2.b0" "Body1 shown"

echo "--- The browser: Copy and Paste on Sketch1's row"
ui_mark
ui_step "right-click Sketch1's row"      ui_click_logged "Browser Root/Sketches/Sketch1" 3
ui_expect_new "Context menu: " "the row's menu"
has "Copy"
lacks "Paste"
ui_step "choose Copy"                    ui_menu_choose "Copy"
ui_expect_new "Copied Sketch1" "Sketch1 copied"
ui_mark
ui_step "right-click Sketch1's row"      ui_click_logged "Browser Root/Sketches/Sketch1" 3
ui_expect_new "Context menu: " "the row's menu"
has "Paste"
ui_mark
ui_step "choose Paste"                   ui_menu_choose "Paste"
ui_expect_new "Pasted Sketch1 as Sketch2 (ok)" "a sketch of its own"
ui_expect_log "Browser Root/Sketches/Sketch2 at" "the browser lists Sketch2"
ui_expect_log "Timeline Sketch2 at" "the timeline shows Sketch2"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_mark
ui_step "undo"                           ui_key ctrl+z
ui_expect_new "Undo: Paste Sketch2" "the paste is one undo step"
ui_mark
ui_step "redo (Ctrl+Y)"                  ui_key ctrl+y
ui_expect_new "Redo: Paste Sketch2" "and one redo step"
ui_step "Escape (clear the selection)"   ui_key Escape

echo "--- The timeline: Sketch2 onto Body1's top face, Sketch1 stays"
ui_mark
ui_step "right-click Sketch2 (timeline)" ui_click_logged "Timeline Sketch2" 3
ui_expect_new "Context menu: " "the item's menu"
has "Copy"
has "Paste"
has "Redefine Sketch Plane"
ui_step "choose Redefine Sketch Plane"   ui_menu_choose "Redefine Sketch Plane"
ui_expect_new "Command Redefine Sketch Plane started" "the panel started"
ui_expect_new "Redefine Sketch Plane Sketch: 1 sketch [sketch F3]" "with Sketch2"
ui_expect_new "Panel Redefine Sketch Plane input plane at" "the panel is laid out"
ui_mark
ui_step "activate Plane"                 ui_click_logged "Panel Redefine Sketch Plane input plane"
ui_expect_new "Pick face F2.b0/F2:end(" "Body1's top face can be picked"
ui_step "pick Body1's top face"          ui_click_pick "face F2.b0/F2:end("
ui_expect_new "Redefine Sketch Plane Plane: 1 face [face F2:end(" "the top face is the plane"
ui_expect_new "Preview Redefine Sketch Plane: ok" "previewed: Sketch2 comes after Extrude1"
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Redefined the plane of Sketch2: face F2:end(" "Sketch2 is on the face"
origin=$(grep -F "Redefined the plane of Sketch2" "$UI_LOG" | tail -1 |
  sed -n 's/.*frame origin (\([^)]*\)), x .*/\1/p')
awk -v got="$origin" 'BEGIN {
  if (split(got, g, /, */) != 3) exit 1
  d = g[1]; if (d < 0) d = -d; if (d > 1e-6) exit 1
  d = g[2]; if (d < 0) d = -d; if (d > 1e-6) exit 1
  d = g[3] - 10; if (d < 0) d = -d; if (d > 1e-6) exit 1
}' || ui_fail "Sketch2's frame origin ($origin) is not on the top face, (0, 0, 10)"
echo "ok   Sketch2's frame is on the top face: ($origin)"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_step "Escape (clear the selection)"   ui_key Escape

echo "--- Deleting Sketch2 leaves Sketch1 and Body1"
ui_mark
ui_step "right-click Sketch2's row"      ui_click_logged "Browser Root/Sketches/Sketch2" 3
ui_expect_new "Context menu: " "the row's menu"
ui_step "choose Delete"                  ui_menu_choose "Delete"
ui_expect_new "Deleted Sketch2" "Sketch2 deleted"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_expect_log "Browser Root/Sketches/Sketch1 at" "Sketch1 stays"
ui_expect_log "Bodies shown: F2.b0" "Body1 stays"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_crashed && ui_fail "the application crashed"
ui_finish "UI Sketch Paste"
