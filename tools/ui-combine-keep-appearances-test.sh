#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSession.hpp app/MainWindow.cpp
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/commands/MoveCommands.cpp app/framework/Appearances.cpp
# check-all sources: core/model/src/document/kept_looks.rs core/model/src/features/kept_faces.rs tools/cli
# Combine's Keep Appearances in the panel (mitcad#5876, follow-up of
# mitcad#5759), through the real UI: a white 40 x 40 x 20 block (Box1,
# F1.b0) and a cherry wood 30 x 30 x 30 block (Box2, F2.b0) over one of
# its corners, the wood's texture drawn in the view.
#   - Combine, Cut, Box2 cut out of Box1, Keep Appearances checked: the
#     preview draws the faces Box2 leaves in Box1 in the wood, textured
#     ("Preview face looks: F1.b0 wood_cherry N textured", "View textured
#     body F1.b0"); OK shows the same faces with the same look ("View face
#     looks: …" exactly as the preview's line), the design keeps the
#     option.
#   - Edit Feature: the panel loads Keep Appearances checked, and its
#     preview shows the same faces again.
#   - Unchecked: the preview and the result show the target's look, no face
#     of its own; the design no longer has the option.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-combine-keep-appearances-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-combine-keep-appearances.XXXXXX") || exit 2
FILE=$WORK/blocks.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# expect_file filter expected description: a jq filter on the saved file.
expect_file() {
  local actual
  actual=$(jq -c "$1" "$FILE") || ui_fail "$3: cannot read $FILE"
  [ "$actual" = "$2" ] || ui_fail "$3: $1 is '$actual', expected '$2'"
  echo "ok   $3"
}

# new_lines: the log since the last ui_mark.
new_lines() { tail -n +$((UI_MARK + 1)) "$UI_LOG"; }

# preview_looks: the last "Preview face looks" line since the last ui_mark,
# without its prefix.
preview_looks() { new_lines | sed -n 's/^.*Preview face looks: //p' | tail -1; }

KEEP='[.. | objects | select(.type? == "combine") | .keep_appearances]'

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 40, "width": 40, "height": 20, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [25, 25],
    "length": 30, "width": 30, "height": 30, "operation": "new_body"}},
  {"cmd": "set_body_appearance", "uid": "F1.b0", "appearance": "paint_white"},
  {"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "wood_cherry"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --open "$FILE"
ui_expect_log "Opened $FILE" "the blocks opened"
ui_step "top view (search)"              ui_command "Top View"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Body F1.b0 at " "the white block shown"
ui_expect_log "Body F2.b0 at " "the wood block shown"
ui_expect_log "View textured body F2.b0: 1 textured looks" "the wood block is drawn with its texture"

echo "--- Combine, Cut, Keep Appearances checked"
ui_mark
ui_step "combine (search)"               ui_command "Combine"
ui_step "pick the white block"           ui_click_logged "Body F1.b0"
ui_expect_new "Combine Target Body: 1 body [body F1.b0]" "the target picked"
ui_step "pick the wood block"            ui_click_logged "Body F2.b0"
ui_expect_new "Combine Tool Bodies: 1 body [body F2.b0]" "the tool picked"
ui_step "Cut"                            ui_choose "Panel Combine input operation" 1
ui_expect_new "Preview Combine: ok" "the cut previewed"
if new_lines | grep -qF "Preview face looks: F1.b0"; then
  ui_fail "the preview gives the faces the wood before Keep Appearances is checked"
fi
echo "ok   unchecked, the preview shows the target's look"
ui_mark
ui_step "Keep Appearances on"            ui_click_logged "Panel Combine input keep_appearances"
ui_expect_new "Preview face looks: F1.b0 wood_cherry " "the preview gives the tool's faces the wood"
ui_expect_new "View textured body F1.b0: 1 textured looks" "the preview draws them with the wood's texture"
previewed=$(preview_looks)
[[ $previewed =~ ^F1\.b0\ wood_cherry\ [1-9][0-9]*\ textured$ ]] ||
  ui_fail "the preview's face looks are '$previewed', expected the wood, textured, on the tool's faces"
echo "ok   previewed: $previewed"
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "View face looks: $previewed" "the result shows the same faces in the same look as the preview"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_save_if_changed "$FILE"
expect_file "$KEEP" '[true]' "the design keeps Keep Appearances"

echo "--- Edit Feature: Keep Appearances loaded checked"
ui_mark
ui_step "double-click Combine1"          ui_double_click_logged "Timeline Combine1"
ui_expect_new "Editing F3 with Combine" "editing the combine"
checks=$(new_lines | sed -n 's/^.*Panel Combine checks: //p' | tail -1)
[[ ", $checks," == *", keep_appearances=on,"* ]] ||
  ui_fail "the panel's checks are '$checks', expected Keep Appearances on"
echo "ok   the panel shows Keep Appearances checked"
ui_expect_new "Preview face looks: $previewed" "its preview shows the same faces again"

echo "--- Unchecked: the target's look"
ui_mark
ui_step "Keep Appearances off"           ui_click_logged "Panel Combine input keep_appearances"
ui_expect_new "Preview face looks: none" "the preview shows the target's look"
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Edited F3" "edited"
ui_sync
if new_lines | grep -qF "View face looks: F1.b0"; then
  ui_fail "a face of the result still shows the wood"
fi
echo "ok   the result shows the target's look"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_save_if_changed "$FILE"
expect_file "$KEEP" '[null]' "the design no longer has Keep Appearances"

ui_finish "UI Combine Keep Appearances"
