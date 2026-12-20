#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/commands/ExtrudeCommands.cpp
# check-all sources: app/MainWindow.cpp app/framework/ModelShapes.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp core/sketch tools/cli
# Extrude started after Sketch Fillet and Trim (mitcad#5659, GitHub
# mitcad/Mitcad#1782), the input script
# tools/ui-scripts/sketch-fillet-trim-extrude.mitcad-ui: a rectangle's
# corner rounded, the sketch finished, edited again, its top line trimmed
# next to the fillet, finished again, then Extrude started. Its Profiles
# input logs where each sketch curve and point is picked (MITCAD_LOG_PICKS,
# ui-test-lib.sh): every one is logged, none left out for an edge without a
# curve, and the app does not abort.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-fillet-trim-extrude-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-sketch-fillet-trim-extrude.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-fillet-trim-extrude.mitcad-ui
"$CLI" run "$here/ui-scripts/sketch-fillet-trim-extrude.json" --save "$WORK/sketch.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/sketch.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Extrude after Sketch Fillet and Trim: driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Extrude started after Sketch Fillet and Trim'
ui_expect_log 'Sketch entity F1/c' 'the sketch curves have their pick places'
# The app's own warnings only: the driver's echo of the script's
# expect-never line ("TestDriver: line N: expect-never '...'") names them
# too. (No pipeline into grep -q under pipefail: ui_expect_new.)
curveless=$(grep -v '^TestDriver: ' "$UI_LOG" | grep -E 'has an edge without a curve|an edge of it has no curve')
if [ -n "$curveless" ]; then
  printf '%s\n' "$curveless" >&2
  ui_fail 'a sketch curve was shown with an edge without a curve'
fi
ui_finish 'UI Extrude after Sketch Fillet and Trim'
