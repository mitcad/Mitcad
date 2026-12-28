#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindow.hpp app/MainWindowSketch3d.cpp app/MainWindowSketchCancel.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/Sketch3dController.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: core/model/src/document/held_placements.rs core/model/src/document/components.rs
# check-all sources: core/model/src/document/plane_geometry.rs app/commands/SketchCommands.cpp app/framework/CommandSession.cpp
# check-all sources: tools/ui-scripts/jointed-component-sketch.mitcad-ui tools/ui-scripts/jointed-component-sketch.json
# check-all sources: tools/ui-joint-lib.sh app/framework/TestDriver.cpp tools/cli
# check-all sources: app/framework/CommandSession.hpp app/framework/MessageLog.cpp app/framework/MessageBand.cpp
# check-all sources: app/sketch/Sketch3dTools.cpp core/model-api/src/sketch3d.rs
# Edit Sketch of a component that only a joint after its sketch places
# (mitcad#6125, Cloud #2345) through the real UI, the input script
# tools/ui-scripts/jointed-component-sketch.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/jointed-component-sketch.json): the
# sketch's curves, dimensions and constraints are where the joint has the
# component from the first frame, a dimension's drag moves neither, and
# Finish Sketch and Cancel Sketch leave the component there; a 3D sketch
# likewise, and the axle projected into and snapped to in the 2D sketch
# comes in where it is shown (mitcad#6140), the message about it information
# as a 3D sketch point's, also with hints kept out of the message band
# (mitcad#6314). The reported design:
# ui-jointed-component-sketch-reported-test.sh. The script also runs on
# Windows (tools/ui-windows-jointed-component-sketch-test.ps1) and macOS
# (tools/ui-macos-jointed-component-sketch-test.sh).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-jointed-component-sketch-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-joint-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-jointed-component-sketch.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

"$cli" run "$here/ui-scripts/jointed-component-sketch.json" --save "$work/axle.mitcad" \
  > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli'
  exit 1
}
ui_start_display

echo "--- A 2D and a 3D sketch of a component placed by a later joint"
run_script "$here/ui-scripts/jointed-component-sketch.mitcad-ui" "$work/axle.mitcad"
ui_expect_log 'Edited sketch F2 in the design: curves from (60.000, 10.000, 5.000), dimensions from (60.000, 10.000, 5.000)' \
  'the sketch edited where the joint has its component'
ui_expect_log 'Edited sketch F3 in the design: curves from (60.000, 10.000, 5.000), dimensions from (60.000, 10.000, 5.000)' \
  'the 3D sketch edited there too'
ui_expect_log 'Projection note: projected where it is shown' "the axle's edge snapped to where it is shown"
ui_expect_log 'Message band full: info projected where it is shown' "Project's note is information, shown with hints off"
ui_expect_log 'Message band full: info the point is where it was placed' "a 3D sketch point's note at the same level"
ui_expect_log 'TestDriver: done' 'a dimension dragged, the sketches finished and cancelled'

ui_finish 'UI Edit Sketch of a component placed by a later joint'
