#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/sketch/SketchChains.cpp app/framework/TestDriver.cpp
# check-all sources: core/model-api/src/sketch_loop.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-project-double-click.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-project-double-click.json
# Project's double-click on another sketch's curve (mitcad#5278, cloud
# report #2022) through the real UI, the shared input script
# tools/ui-scripts/sketch-project-double-click.mitcad-ui (also run by
# tools/ui-windows-sketch-project-double-click-test.ps1) on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-project-double-click.json):
# Project with Options… takes a rectangle side's loop into Geometry; in
# Project a single click projects one curve, a double-click on a rectangle
# side its four sides as one undo step (the first click's side not taken
# back), on the line leaving its corner that line alone, and on an open
# polyline's line the polyline's lines not in the sketch yet; a single
# click still takes back one pick.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-project-double-click-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-sketch-project-double-click.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-project-double-click.mitcad-ui
"$CLI" run "$here/ui-scripts/sketch-project-double-click.json" --save "$WORK/project-double-click.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/project-double-click.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch project double-click driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Project Geometry: loop c3, c6, c8, c10 of F1 applied' 'a double-click projects the rectangle'
ui_expect_log 'Project Geometry: chain c13, c16, c18 of F1 applied' 'a double-click projects the polyline'
ui_expect_log 'TestDriver: done' "Project's double-click projects a curve's loop or chain"
ui_finish 'UI sketch project double-click'
