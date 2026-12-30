#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/OcctViewer.cpp app/framework/Selection.cpp app/framework/Selection.hpp
# check-all sources: core/model-api/src/sketch.rs core/model-api/src/sketch_plane.rs tools/cli
# Create Sketch on a Coordinate System (mitcad#5469, cloud report #2115),
# through the real UI, on a design mitcad-cli makes: CoordinateSystem1 at
# (10, 10, 10) with its Z along the design's +Y (the XZ plane's normal) and
# its X along the design's +Z, so its Y is the design's +X. The upright turn
# of Create Sketch (mitcad#692) would put the design's +Z up and turn the
# sketch off the frame's X; the sketch keeps the frame's axes instead:
#   - its triad's Z line: the frame itself, x (0, 0, 1), y (1, 0, 0);
#   - its X line: the frame's YZ plane, x along its Y, y along its Z,
#     normal its X;
#   - its Y line: the frame's XZ plane, x along its X, y along its Z,
#     normal its -Y;
# and the Sketch Palette names the plane ("On: YZ plane of
# CoordinateSystem1").
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-coordinate-system-sketch-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-coordinate-system-sketch.XXXXXX") || exit 2
FILE=$WORK/frame.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

# CoordinateSystem1 (F1): origin (10, 10, 10), Z the XZ plane's normal
# (+Y), X the Z axis (+Z), so Y = Z x X = +X.
cat > "$WORK/model.json" << EOF
[
  {"cmd": "add_feature", "def": {"type": "coordinate_system",
    "origin": {"point": [10, 10, 10]}, "z_axis": "xz", "x_axis": "z"}},
  {"expect": {"bodies": 0}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_wait_idle

# sketch_on line plane frame palette: Create Sketch, a click on the
# triad's `line` ("X", "Y" or "Z"), the sketch's logged frame and the
# Sketch Palette's plane line, then Finish Sketch. A new sketch left empty
# is taken back as it finishes, so each one is Sketch1.
sketch_on() {
  echo "--- Create Sketch on the triad's $1 line"
  ui_mark
  ui_step "create sketch (search)"       ui_command "Create Sketch"
  ui_expect_new "Create Sketch: select a plane" "Create Sketch asks for a plane"
  ui_sync
  ui_step "pick the $1 line"             ui_click_logged "Datum F1 $1 line"
  ui_expect_new "Sketch started on F1" "a sketch on CoordinateSystem1 from its $1 line"
  if [ -n "$2" ]; then
    ui_expect_new "Create Sketch on the $2 plane of F1" "the $1 line gives the frame's $2 plane"
  fi
  ui_expect_new "Sketch frame $3" "$4"
  ui_expect_new "Palette sketch plane: $5" "the Sketch Palette says what it lies on"
  ui_step "finish sketch (Ctrl+Enter)"   ui_key ctrl+Return
  ui_expect_new "Sketch finished" "the sketch finished"
  ui_wait_idle
}

sketch_on Z "" "x (0, 0, 1), y (1, 0, 0), normal (0, 1, 0)" \
  "the sketch keeps the frame's X and Y, no upright turn" "Sketch1: On: CoordinateSystem1"
sketch_on X YZ "x (1, 0, 0), y (0, 1, 0), normal (0, 0, 1)" \
  "the sketch's x along the frame's Y, y along its Z" "Sketch1: On: YZ plane of CoordinateSystem1"
sketch_on Y XZ "x (0, 0, 1), y (0, 1, 0), normal (-1, 0, 0)" \
  "the sketch's x along the frame's X, y along its Z, seen from its -Y" "Sketch1: On: XZ plane of CoordinateSystem1"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI coordinate system sketch"
