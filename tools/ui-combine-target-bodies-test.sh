#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MoveCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionPicks.cpp
# check-all sources: core/model/src/features/combine.rs core/model/src/features/extrude_scope.rs
# check-all sources: core/model-leaves/src/assembly_cut.rs core/model/src/sheet core/model-leaves/src/sheet tools/cli
# Combine Cut of Target Bodies picked one by one (mitcad#3486, the UI test
# of mitcad#3230), through the real UI. Cover:1 is a folded sheet, Bracket
# a solid block placed twice (Bracket:1, Bracket:2), the root has a Plate,
# a Spare block and a long bar, the tool, whose 5 mm wide edge strip goes
# through every one of them:
#   - Combine, Target Body the Plate, Operation Cut, Targets Bodies: Target
#     Bodies starts with the Plate; Cover's sheet and the block where
#     Bracket:1 and where Bracket:2 show it picked as well, the field
#     naming each with its occurrence. The tool picked as a target too is
#     refused in words and taken out again.
#   - OK: one timeline feature cuts only the picked bodies: the Plate and
#     the sheet in their definitions, the block at each occurrence
#     (machined, Bracket's own design as it was), the Spare block reached
#     but not picked kept, the tool consumed; the sheet's walls square to
#     it, its Flat Pattern still valid. The file keeps the bodies each
#     where it was picked.
#   - Edit reopens it with Bodies and the same Target Bodies, and so does
#     an edit after saving and opening again.
#   - Bracket's block suppressed (an earlier change removes a picked
#     body): the cut fails before it cuts anything, the edit's preview
#     names the failing target's occurrence and the field says the body is
#     missing, in words.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-combine-target-bodies-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-combine-target-bodies.XXXXXX)
FILE=$WORK/target-bodies.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

GONE="A target body is no longer there: an earlier change removed it or moved it to another component. Pick the target bodies again."

# expect_file expression expected description: a Python expression on the
# saved project file (doc; cut: its one Combine).
expect_file() {
  local actual
  actual=$(python3 -c 'import json, sys
doc = json.load(open(sys.argv[1]))
cuts = [f for f in doc["features"] if f["type"] == "combine"]
cut = cuts[0] if cuts else {}
print(eval(sys.argv[2]))' "$FILE" "$1") || ui_fail "$3: cannot read $FILE"
  [ "$actual" = "$2" ] || ui_fail "$3: $1 is '$actual', expected '$2'"
  echo "ok   $3"
}

# expect_removed body mm3 description: the last volume change logged for
# the body took that much material away (a sheet's volume before the cut
# is its bends' and reliefs').
expect_removed() {
  local change
  change=$(sed -n "s/.*($1): volume \([0-9.]*\) -> \([0-9.]*\) mm3$/\1 \2/p" "$UI_LOG" | tail -1)
  [ -n "$change" ] || ui_fail "$3: no volume change logged"
  awk -v c="$change" -v e="$2" 'BEGIN { split(c, v, " "); exit !((v[1] - v[2] - e) ^ 2 < 0.05 ^ 2) }' ||
    ui_fail "$3: $change mm3, expected $2 mm3 less"
  echo "ok   $3: $change mm3"
}

# not_new "text" description: the text is not in the log since the mark.
not_new() {
  # (Not a pipeline into grep -q under pipefail: ui_expect_new.)
  if grep -qF -- "$1" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG"); then
    ui_fail "$2: '$1' logged"
  fi
  echo "ok   $2"
}

# The rules (F1) of the root: 1 mm sheet. Cover (C1, O1): a 60 x 30 face
# (F3.b0, F2's rectangle) at x in [0, 60], y in [5, 35], z in [0, 1], a
# flange at 70 degrees on its far edge (F4). Bracket (C2): a block of 30 x
# 30 x 10 (F5.b0) at x in [80, 110], y in [5, 35], placed at the origin
# (Bracket:1, O2) and 40 along X (Bracket:2, O3). The root, active: Plate
# (F6.b0) at x in [160, 190], Spare (F7.b0) at x in [200, 230], both 30 x
# 30 x 10 like the block, and the tool (F8.b0), a bar of 250 x 10 x 60 at x
# in [-10, 240], y in [0, 10]: it takes the strip y in [5, 10] off each
# body. Each body's middle lies outside the bar, so a click there in the
# top view picks that body. Body names in timeline order: Cover the sheet
# and Bracket the block (each its component's only body, named after it,
# mitcad#5791), Body1 the Plate, Body2 the Spare, Body3 the tool.
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
cat > "$WORK/model.json" << EOF
[
  {"cmd": "add_feature", "def": {"type": "sheet_rules", "thickness": 1, "bend_radius": 1,
    "allowance": {"type": "k_factor", "k": 0.44}, "reference_side": "front",
    "bend_relief": {"type": "rectangular", "width": 1, "depth": 2},
    "corner_relief": {"type": "round", "width": 1, "depth": 2}}},
  {"cmd": "create_component", "name": "Cover"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 5], "width": 60, "height": 30},
  {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1", "profiles": [{"sketch": "F2", "region": "$R"}]}},
  {"cmd": "add_feature", "def": {"type": "sheet_flange", "body": "F3.b0",
    "boundary": {"panel": {"feature": "F3", "slot": 0}, "curve": {"type": "sketch", "sketch": "F2", "segment": "c3[c2,c4]"}},
    "angle": 1.2217304763960306, "length": {"mode": "tangent", "value": 51.44450331310999},
    "position": "edge", "offsets": {"start": 5, "end": 5}}},
  {"expect": {"feature": "F4", "status": "ok", "body": "F3.b0"}},
  {"expect": {"query": {"query": "sheet_state", "body": "F3.b0"}, "result": {"status": "valid"}}},
  {"cmd": "activate_component", "component": "C0"},
  {"cmd": "create_component", "name": "Bracket"},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [80, 5], "length": 30, "width": 30,
    "height": 10, "operation": "new_body"}},
  {"expect": {"feature": "F5", "status": "ok", "body": "F5.b0", "volume": 9000}},
  {"cmd": "activate_component", "component": "C0"},
  {"cmd": "copy_occurrence", "occurrence": "O2", "transform": {"translation": [40, 0, 0]}},
  {"cmd": "activate_component", "component": "C0"},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [160, 5], "length": 30, "width": 30,
    "height": 10, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [200, 5], "length": 30, "width": 30,
    "height": 10, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-10, 0], "length": 250, "width": 10,
    "height": 60, "operation": "new_body"}},
  {"expect": {"feature": "F8", "status": "ok", "body": "F8.b0", "volume": 150000}},
  {"cmd": "set_flat_pattern", "body": "F3.b0"},
  {"expect": {"query": {"query": "instances"}, "some": {"occurrence": "Bracket:2", "body": "F5.b0"}}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --open "$FILE"
ui_step "top view (search)"              ui_command "Top View"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Bodies shown: " "the design is shown"
ui_expect_log "Body F5.b0 in O3 at " "Bracket:2's block shown"
ui_expect_log "Body F8.b0 at " "the tool shown"

echo "--- Combine: Target Body the Plate, then Cut and Targets Bodies"
ui_mark
ui_step "combine (search)"               ui_command "Combine"
ui_expect_new "Command Combine started" "Combine started"
ui_step "pick the Plate"                 ui_click_logged "Body F6.b0"
ui_expect_new "Combine Target Body: 1 body [body F6.b0]" "the Plate picked as the Target Body"
ui_mark
ui_step "Cut"                            ui_choose "Panel Combine input operation" 1
ui_expect_new "Combine: Operation = Cut" "Cut chosen"
ui_sync
ui_mark
# One Body, Bodies, Components (an assembly).
ui_step "Targets: Bodies"                ui_choose "Panel Combine input targets" 1
ui_expect_new "Combine: Targets = Bodies" "Bodies chosen"
ui_sync

echo "--- Target Bodies in two occurrences of one component, a folded sheet and a solid"
ui_mark
ui_step "Target Bodies"                  ui_click_logged "Panel Combine input target_bodies"
ui_step "pick Cover's sheet"             ui_click_logged "Body F3.b0 in O1"
# Bodies starts with the Target Body picked before.
ui_expect_new "Combine Target Bodies: 2 bodies [body F6.b0; body F3.b0 in O1]" \
  "the sheet added to the Plate"
ui_step "pick the block in Bracket:1"    ui_click_logged "Body F5.b0 in O2"
ui_expect_new "Combine Target Bodies: 3 bodies [body F6.b0; body F3.b0 in O1; body F5.b0 in O2]" \
  "the block picked where Bracket:1 shows it"
ui_step "pick the block in Bracket:2"    ui_click_logged "Body F5.b0 in O3"
ui_expect_new "Combine Target Bodies: 4 bodies [body F6.b0; body F3.b0 in O1; body F5.b0 in O2; body F5.b0 in O3]" \
  "the same block picked where Bracket:2 shows it: a target of its own"
ui_expect_new "Combine Target Bodies listed: Body1, Cover (Cover:1), Bracket (Bracket:1), Bracket (Bracket:2)" \
  "the field names each body with its occurrence"
not_new "Activated " "picking the targets activates no component"

echo "--- The tool among the targets is refused in words"
ui_mark
ui_step "pick the tool as a target"      ui_click_logged "Body F8.b0"
ui_expect_new "Combine Target Bodies: 5 bodies [" "the tool taken as a fifth target"
ui_step "Tool Bodies"                    ui_click_logged "Panel Combine input tools"
ui_step "pick the tool"                  ui_click_logged "Body F8.b0"
ui_expect_new "Combine Tool Bodies: 1 body [body F8.b0]" "the tool picked"
ui_expect_new "Preview Combine: not built: A target body cannot be a tool too." "refused in words"
ui_expect_new "Panel Combine error: A target body cannot be a tool too." "said in the panel"
ui_mark
ui_step "Target Bodies again"            ui_click_logged "Panel Combine input target_bodies"
ui_step "take the tool out"              ui_click_logged "Body F8.b0"
ui_expect_new "Combine Target Bodies: 4 bodies [body F6.b0; body F3.b0 in O1; body F5.b0 in O2; body F5.b0 in O3]" \
  "the tool taken out of the targets"
ui_expect_new "Preview Combine: ok" "previewed"

echo "--- OK: one feature cuts only the picked bodies"
ui_mark
ui_step "OK"                             ui_click_logged "Panel Combine OK"
# The strip y in [5, 10] off the Plate: 30 x 5 x 10 of 9000 mm3.
ui_expect_volume "(F6.b0): volume 9000.000 -> \([0-9.]*\) mm3" 7500 "the Plate cut in its definition"
# Off the sheet's flat face, square to it: 60 x 5 x 1 mm3.
expect_removed "F3.b0" 300 "the sheet cut in its definition"
ui_expect_new "Removed body Body3 (F8.b0)" "the tool consumed"
# Bracket's own design stays as it is: each occurrence is machined
# (checked on the file below), and the Spare block was not picked.
not_new "(F5.b0): volume" "Bracket's block kept in its design"
not_new "(F7.b0): volume" "the Spare block, reached but not picked, kept"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_mark
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
expect_file 'len(cuts), cut["operation"], cut["tools"], "target" in cut, cut.get("sheet_walls")' \
  "(1, 'cut', ['F8.b0'], False, 'square')" "one Combine Cut of the tool, no target body, walls square"
expect_file 'cut["cut_scope"]["targets"]["type"], cut["cut_scope"]["context"]["component"], cut["cut_scope"]["context"]["occurrence"]' \
  "('explicit', 'C0', '')" "an explicit scope at the root"
expect_file 'sorted((b["component"], b["occurrence"], b["body"]) for b in cut["cut_scope"]["targets"]["bodies"])' \
  "[('C0', '', 'F6.b0'), ('C1', 'O1', 'F3.b0'), ('C2', 'O2', 'F5.b0'), ('C2', 'O3', 'F5.b0')]" \
  "the Target Bodies each where it was picked"
# What the file builds: the sheet still sheet metal with its Flat Pattern
# (one outline, the strip off it), the block cut where each occurrence
# shows it, the Spare block and Bracket's design as they were.
cat > "$WORK/check.json" << 'EOF'
[
  {"expect": {"feature": "Combine1", "status": "ok"}},
  {"expect": {"query": {"query": "sheet_state", "body": "F3.b0"}, "result": {"status": "valid"}}},
  {"expect": {"query": {"query": "flat_pattern", "body": "F3.b0"}, "result": {"diagnostics": []}}},
  {"expect": {"query": {"query": "flat_pattern", "body": "F3.b0"}, "result": {"status": "valid", "regions": [{"loops": [{}]}]}}},
  {"expect": {"body": "F6.b0", "volume": 7500}},
  {"expect": {"body": "F7.b0", "volume": 9000}},
  {"expect": {"body": "F5.b0", "volume": 9000}},
  {"expect": {"query": {"query": "instances", "properties": true}, "some": {"occurrence": "Bracket:1", "volume": 7500}}},
  {"expect": {"query": {"query": "instances", "properties": true}, "some": {"occurrence": "Bracket:2", "volume": 7500}}},
  {"expect": {"query": {"query": "instances", "properties": true}, "none": {"occurrence": "Bracket:1", "volume": 9000}}},
  {"expect": {"query": {"query": "instances", "properties": true}, "none": {"occurrence": "Bracket:2", "volume": 9000}}},
  {"expect": {"query": {"query": "instances", "properties": true}, "none": {"body": "F8.b0"}}}
]
EOF
"$CLI" run "$WORK/check.json" --open "$FILE" > "$WORK/check.log" 2>&1 || { cat "$WORK/check.log"; ui_fail "the saved cut"; }
echo "ok   the sheet keeps its Flat Pattern, each Bracket occurrence cut, only the picked bodies changed"

# expect_edit description [menu]: Combine1 edited, by a double-click or by
# its menu's Edit Feature, shows the cut as OK wrote it, then Esc leaves it
# as it is.
expect_edit() {
  ui_mark
  if [ "${2:-}" = menu ]; then
    ui_step "right-click Combine1"       ui_click_logged "Timeline Combine1" 3
    ui_expect_new "Context menu: Edit Feature" "the timeline menu ($1)"
    ui_step "Edit Feature"               ui_logged_menu_choose "Context menu: " "Edit Feature"
  else
    ui_step "double-click Combine1"      ui_double_click_logged "Timeline Combine1"
  fi
  ui_expect_new "Editing F9 with Combine" "editing the combine ($1)"
  ui_expect_new "Panel Combine choices: operation=cut, targets=bodies, sheet_walls=square" "Cut of Bodies ($1)"
  ui_expect_new "Combine Target Bodies: 4 bodies [body F6.b0; body F3.b0 in O1; body F5.b0 in O2; body F5.b0 in O3]" \
    "the same Target Bodies ($1)"
  ui_expect_new "Combine Target Bodies listed: Body1, Cover (Cover:1), Bracket (Bracket:1), Bracket (Bracket:2)" \
    "named with their occurrences ($1)"
  ui_expect_new "Combine Tool Bodies: 1 body [body F8.b0]" "the same tool ($1)"
  ui_expect_new "Preview Combine: ok" "previewed ($1)"
  ui_step "cancel (Esc)"                 ui_key Escape
  ui_sync
  not_new "Edited F9" "left as it was ($1)"
  not_new "no edit panel" "its panel, not the notice of a feature without one ($1)"
}

echo "--- Edit reopens it with Bodies and the same Target Bodies"
expect_edit "edited"

echo "--- Opened again: the same"
ui_stop_app
ui_start_app --open "$FILE"
ui_expect_log "Timeline Combine1 at " "the combine in the timeline"
expect_edit "opened again"
expect_edit "opened again, Edit Feature" menu
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- A picked body gone: the cut fails before it cuts anything"
ui_stop_app
# Bracket's block suppressed: the cut no longer finds it where Bracket:1
# and Bracket:2 show it. The first failing target named by its occurrence;
# the Plate, the sheet and the tool stay as they were.
cat > "$WORK/gone.json" << EOF
[
  {"cmd": "suppress_feature", "uid": "F5"},
  {"expect": {"feature": "Combine1", "status": "error", "error_contains": "Root / Bracket:1: $GONE"}},
  {"expect": {"body": "F6.b0", "volume": 9000}},
  {"expect": {"query": {"query": "instances"}, "some": {"body": "F8.b0"}}}
]
EOF
"$CLI" run "$WORK/gone.json" --open "$FILE" --save "$FILE" > "$WORK/gone.log" 2>&1 ||
  { cat "$WORK/gone.log"; ui_fail "the cut with a gone body"; }
echo "ok   the cut fails, naming the occurrence, and nothing is cut"
ui_start_app --open "$FILE"
ui_expect_log "Timeline Combine1 at " "the failing combine in the timeline"
ui_mark
ui_step "double-click Combine1"          ui_double_click_logged "Timeline Combine1"
ui_expect_new "Editing F9 with Combine" "editing the failing combine"
ui_expect_new "Preview Combine: failed: Root / Bracket:1: $GONE" "the preview names the failing target and says why"
ui_expect_new "Panel Combine error: " "an error in the panel"
errors=$(grep -F "Panel Combine error: " < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") || true)
[[ $errors == *"Bracket:1"* ]] || ui_fail "the panel's error does not name the failing target: $errors"
echo "ok   the panel's error names the failing target"
ui_expect_new "Missing body (Bracket:1), Missing body (Bracket:2)" "the field says the gone body is missing"
# In words: no body ids in the field.
listed=$(grep -F "Combine Target Bodies listed: " "$UI_LOG" | tail -1)
if grep -qE '\bF[0-9]+\.b[0-9]+\b' <<< "$listed"; then
  ui_fail "the field shows a body id: $listed"
fi
echo "ok   the field shows no ids"
ui_step "cancel (Esc)"                   ui_key Escape
ui_sync
not_new "Edited F9" "nothing changed"
not_new "(F6.b0): volume" "the Plate not cut"
ui_crashed && ui_fail "the application crashed"

ui_finish "UI combine target bodies test"
