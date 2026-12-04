#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/MainWindow.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp
# check-all sources: core/model/src/document/plane_geometry.rs core/model-base/src/developed.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-curved-face-edges.mitcad-ui tools/ui-scripts/sketch-curved-face-edges.json
# check-all sources: tools/ui-scripts/sketch-curved-face-edges-check.json
# The face's own edges in sketches on curved faces (mitcad#3324) through
# the real UI, the shared input script
# tools/ui-scripts/sketch-curved-face-edges.mitcad-ui (also run by
# tools/ui-macos-sketch-curved-face-edges-test.sh) on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-curved-face-edges.json: three
# quarters of a cylinder and of a cone, a sketch with free points on each
# side): Coincident of a point with an end arc by preselection and with a
# straight edge along the face by picks in the tool, on both, the edges
# projected (linked) in the constraint's undo step, a projection used
# again; the saved design checked by mitcad-cli with the cylinder's radius
# and length changed (tools/ui-scripts/sketch-curved-face-edges-check.json):
# the points stay on the edges.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-curved-face-edges-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-curved-face-edges.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-curved-face-edges.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-curved-face-edges.json" --save "$work/faces.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/faces.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'face edges driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log "Projected the body edge E{F2:side(c2" "the cylinder's top arc projected by the preselected Coincident"
ui_expect_log "Coincident picked the body edge E{F4:side(c4" "the cone's straight edge picked in Coincident"
ui_expect_log 'TestDriver: done' 'coincident points on the edges of a cylinder and a cone, saved'
"$cli" run "$here/ui-scripts/sketch-curved-face-edges-check.json" --open "$work/faces.mitcad" > "$work/check.log" 2>&1 ||
  { cat "$work/check.log" >&2; ui_fail 'the saved points do not follow the edges'; }
echo 'ok   the saved points stay on the edges with a new radius and length'
ui_finish 'UI face edges in sketches on curved faces'
