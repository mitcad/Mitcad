#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MountCommands.cpp app/library app/files
# check-all sources: core/model/src/document/mounts.rs core/model/src/document/mount_size.rs core/model-api/src/mounts.rs
# check-all sources: core/vcs/src/library tools/cli
# A pin placed directly in another component's hole through the real UI
# (mitcad#6398), on synthetic parts mitcad-cli makes in a local git
# repository (no network): a fork with a hole of 8 mm and its mount frame
# `pin` in the hole's upper face, placed in the design already, and a pin in
# the sizes 6, 8 and 10 with its frame `outside`, inserted in the size 6.
#   1. The rim of the fork's hole clicked in Place Component: the pin goes
#      on the fork's own hole frame.
#   2. Mount Frame's By Diameter: the pin of 8 mm, the pick kept.
#   3. Place (Enter): the pin starts at the hole's face, on its axis, by a
#      rigid joint, and shares no volume with the fork.
#   4. One Undo takes the pin and its joint back.
#
# Runs headless on Xvfb (see ui-test-lib.sh). Its files stay in
# build/ui-mount-pin.* in a run by hand, for a look after a failure (a pass
# removes them); a check's run has them in its temporary folder (TMPDIR),
# which goes with the test.
# Usage: tools/ui-mount-pin-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-mount-pin.XXXXXX") || exit 2
trap ui_cleanup EXIT
export MITCAD_LIBRARIES_DIR=$WORK/cache
LIB=$WORK/pins
SCENE=$WORK/scene.mitcad
g() { git -C "$LIB" -c user.name=T -c user.email=t@example.invalid "$@" > /dev/null; }

# run name [options of mitcad-cli run...]: the commands of <name>.json.
run() {
  "$CLI" run "$WORK/$1.json" "${@:2}" > "$WORK/$1.log" 2>&1 ||
    { cat "$WORK/$1.log"; ui_fail "mitcad-cli: $1"; }
}

# The fork: two ears of 10 mm, the hole of 8 mm through both on the z axis,
# its frame in the upper face (z = 30).
cat > "$WORK/fork.json" << 'JSON'
[{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-20, -15], "length": 40, "width": 30,
   "height": 30, "operation": "new_body"}},
 {"cmd": "add_feature", "def": {"type": "box", "plane": {"origin": [0, 0, 10], "normal": [0, 0, 1]},
   "corner": [-12, -15], "length": 32, "width": 30, "height": 10, "operation": "cut", "participants": ["F1.b0"]}},
 {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 8, "height": 30,
   "operation": "cut", "participants": ["F1.b0"]}},
 {"cmd": "add_feature", "def": {"type": "joint_origin",
   "geometry": {"origin": [0, 0, 30], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
   "mount": {"name": "pin", "kind": "hole", "diameter": 8}}},
 {"expect": {"bodies": 1}}]
JSON
# The pin, 40 long, its frame at the end it goes in with, z along it.
cat > "$WORK/pin.json" << 'JSON'
[{"cmd": "add_parameter", "name": "Size", "expression": "'6'"},
 {"cmd": "add_parameter", "name": "Pin_D", "expression": "6 mm"},
 {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": "Pin_D",
   "height": 40, "operation": "new_body"}},
 {"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": "xy",
   "mount": {"name": "outside", "kind": "shaft", "diameter": "Pin_D"}}},
 {"cmd": "set_configurations", "configurations": {"options": ["Size"], "closed": true, "parameters": ["Pin_D"],
   "default": "6", "rows": [
     {"name": "6", "values": {"Size": "'6'", "Pin_D": "6 mm"}},
     {"name": "8", "values": {"Size": "'8'", "Pin_D": "8 mm"}},
     {"name": "10", "values": {"Size": "'10'", "Pin_D": "10 mm"}}]}},
 {"expect": {"bodies": 1}}]
JSON
run fork --save "$WORK/fork.mitcad"
run pin --save "$WORK/pin.mitcad"
"$CLI" library init "$LIB" --id test-pins --name "Test pins" --license CC0-1.0 --author "Pin Tester" \
  > /dev/null || ui_fail "library init"
"$CLI" library add "$LIB" "$WORK/fork.mitcad" --id fork --name "Fork" --category forks > /dev/null ||
  ui_fail "library add fork"
"$CLI" library add "$LIB" "$WORK/pin.mitcad" --id round-pin --name "Round pin" --category pins > /dev/null ||
  ui_fail "library add round-pin"
"$CLI" library check "$LIB" > /dev/null || ui_fail "the library has errors"
g add -A
g commit -q -m "Pins"
g tag v1.0.0
"$CLI" library fetch "$LIB" > /dev/null || ui_fail "library fetch"
echo "ok   the library of the fork and the pin, fetched"

# The design with the fork placed.
cat > "$WORK/scene.json" << JSON
[{"cmd": "insert_component", "library": {"id": "test-pins", "url": "$LIB", "rev": "v1.0.0", "component": "fork"},
  "name": "Fork"}]
JSON
run scene --save "$SCENE" --answers "$WORK/scene-answers.json"
BODY=$(python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))[0]["bodies"][0])' \
  "$WORK/scene-answers.json") || ui_fail "the fork's body"
# The hole's rim on the upper face, by its centre: a linked body's edges
# have the names the link gives them.
echo "[{\"query\": {\"query\": \"edges\", \"body\": \"$BODY\", \"geometry\": true}}]" > "$WORK/edges.json"
run edges --open "$SCENE" --answers "$WORK/edges-answers.json"
cat > "$WORK/rim.py" << 'PY'
import json
import sys

for edge in json.load(open(sys.argv[1], encoding="utf-8"))[0]:
    centre = edge.get("center")
    if centre and max(abs(a - b) for a, b in zip(centre, [0, 0, 30])) < 1e-6:
        print(edge["name"])
        break
PY
RIM=$(python3 -I "$WORK/rim.py" "$WORK/edges-answers.json")
[ -n "$RIM" ] || { cat "$WORK/edges-answers.json"; ui_fail "no rim at the fork's upper face"; }

# check "description" expectations...: the saved design opened by mitcad-cli.
check() {
  local description=$1; shift
  local IFS=,
  echo "[$*]" > "$WORK/check.json"
  "$CLI" run "$WORK/check.json" --open "$SCENE" > "$WORK/check.log" 2>&1 ||
    { cat "$WORK/check.log"; ui_fail "$description"; }
  echo "ok   $description"
}

save() {
  ui_mark
  ui_key ctrl+s
  ui_expect_new_start "Saved $SCENE" "saved"
}

ui_start_display
ui_start_app --open "$SCENE"
ui_step "fit (F6)"                         ui_key F6

echo "--- 1. The rim of the fork's hole: the pin goes on the hole's own frame"
ui_mark
ui_step "Insert from Library"              ui_command "Insert from Library"
ui_focus_dialog '^Insert from Library$'
ui_step "search Round pin"                 xdotool type --delay 40 "Round pin"
ui_expect_new "Library browser selected test-pins/round-pin: version " "the pin selected"
ui_step "Insert (Alt+I)"                   ui_key alt+i
ui_focus_main
ui_expect_new "has mount frames outside (into a hole, fixed)" "the pin has its frame"
ui_expect_new "Command Place Component started" "Place Component started"
ui_mark
ui_step "click the rim ($RIM)"             ui_click_pick "edge $BODY/$RIM at"
ui_expect_new ": frame outside (shaft), rigid joint, on Fork:1, hole pin" "on the hole's own frame" 20

echo "--- 2. Mount Frame, By Diameter: the size of the hole, the pick kept"
ui_mark
# Automatic, the frame, the frame By Diameter.
ui_step "By Diameter"                      ui_choose "Panel Place Component input frame" 2
ui_expect_new "on Fork:1, hole pin, size 8 by diameter" "the pin of 8 mm on the same hole" 20

echo "--- 3. Place"
ui_mark
ui_step "Place (Enter)"                    ui_key Return
ui_expect_new "Placed part Round pin (linked) from test-pins " "the pin placed" 30
ui_expect_new "by its frame outside on Fork:1, hole pin, size 8 by diameter: rigid joint " "a rigid joint to the hole"
ui_expect_new "at (0, 0, 30)" "it starts at the hole's face, on its axis"
ui_step "close (Escape)"                   ui_key Escape
save
check "the pin of 8 mm is in the hole, without a clash" \
  '{"expect": {"bodies": 2}}' \
  '{"expect": {"query": {"query": "joints"}, "result": {"joints": [{"kind": "rigid", "solved": true}]}}}' \
  '{"expect": {"query": {"query": "interference"}, "result": {"bodies": 2, "pairs": []}}}'

echo "--- 4. One undo step"
ui_mark
ui_step "Undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_new "Undo: Insert Round pin" "the insert undone"
save
check "one Undo took the pin and its joint back" \
  '{"expect": {"bodies": 1}}' \
  '{"expect": {"query": {"query": "joints"}, "result": {"joints": []}}}'

ui_stop_app
ui_finish "a pin placed in another component's hole"
rm -rf -- "${WORK:?}"
