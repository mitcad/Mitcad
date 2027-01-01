#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/CommandSupport.cpp app/commands/ProfilePicks.cpp
# check-all sources: app/framework/Command.hpp app/framework/CommandSession.cpp app/MainWindowContextMenu.cpp
# check-all sources: core/model/src/features/extrude.rs core/ffi-kernel/src/kernel/face_extrude.rs
# check-all sources: core/cpp/bridge/face_extrude.cpp geometry/src/face_extrude.cpp tools/cli
# check-all sources: app/commands/SketchNormal.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/extrude-face.mitcad-ui
# Extrude with a planar body face as the profile (mitcad#535) through the
# real UI, the input script tools/ui-scripts/extrude-face.mitcad-ui on
# designs mitcad-cli makes:
#   1. One imported 20 mm cube (written to STEP and read back: a base
#      feature, no sketch at all). Extrude starts with no profile; a face
#      picked in the view is the profile, Join is chosen automatically, 5 mm
#      out: the cube grows by 2000 mm3. Edited from the timeline to 8 mm:
#      3200 mm3; one undo goes back to 5 mm.
#   2. A 20 mm cube from a sketch (Body1, F2.b0), a sphere beside it
#      (F3.b0) and an unused square sketch (Sketch3, F4), whose square
#      would be the newest profile:
#      - E with nothing selected: the square is the profile; 3 mm typed, a click on
#        the cube's side is not taken beside it (mitcad#868), the status
#        bar says what to click instead, no error in the panel;
#      - the cube's side x = 20 selected, E: the side is the profile, not
#        the square; New Body chosen by hand, 5 mm with a taper of 5
#        degrees (mitcad#547): a new body of 2000 + 1000 t + 500 t^2 / 3
#        mm3 (t = tan 5 degrees: 2088.764 mm3);
#      - the context menu on the cube's top offers Extrude in Solid; Solid >
#        Extrude starts with the top, 5 mm into the cube is Cut, chosen
#        automatically: 8000 -> 6000 mm3;
#      - the sphere's face selected, E: refused on the panel as not planar,
#        and the square does not stand in for it.
#   3. A square sketch in component Brace, whose occurrence is turned a
#      quarter about X (mitcad#958): Extrude's distance arrow points along
#      the sketch's normal in the design (-Y), not the component's +Z.
#      Brace stays active: Extrude takes a profile by itself only of the
#      active component's sketches (mitcad#3642).
# The application's own test driver gives the input and reads the log, in one
# start for the three designs (mitcad#7880): steps of the shell start many
# short programs, which a node reads from the file server.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-extrude-face-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-extrude-face.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
export MITCAD_TEST_WORK=$WORK
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

cat > "$WORK/cube.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"expect": {"body": "Body1", "volume": 8000, "tolerance": 1e-9}},
  {"cmd": "export", "path": "$WORK/cube.step"}
]
EOF
cat > "$WORK/imported.json" << EOF
[
  {"cmd": "import_file", "path": "$WORK/cube.step"},
  {"expect": {"feature": "Base1", "status": "ok", "volume": 8000, "tolerance": 1e-6}}
]
EOF
cat > "$WORK/turned.json" << EOF
[
  {"cmd": "create_component", "name": "Brace", "transform": [[1, 0, 0, 0], [0, 0, -1, 0], [0, 1, 0, 30]]},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20}
]
EOF
cat > "$WORK/block.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "sphere", "plane": "xy", "center": [60, 10], "diameter": 20,
    "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [-40, 0], "width": 10, "height": 10}
]
EOF
"$CLI" run "$WORK/cube.json" --save "$WORK/cube.mitcad" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli cube"; }
"$CLI" run "$WORK/imported.json" --save "$WORK/imported.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli imported"; }
"$CLI" run "$WORK/block.json" --save "$WORK/block.mitcad" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli block"; }
"$CLI" run "$WORK/turned.json" --save "$WORK/turned.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli turned"; }

ui_start_display

echo "=== Extrude of body faces: imported, beside an unused sketch; a sketch in a turned occurrence"
export MITCAD_TEST_INPUT=$ROOT/tools/ui-scripts/extrude-face.mitcad-ui
ui_start_app --ui=qt --no-mcp --open "$WORK/imported.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the input script did not end"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log "TestDriver: done" "the input script ran to its end"
ui_finish "UI extrude face"
