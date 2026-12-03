#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model/src/document/plane_geometry.rs core/model-api/src/sketch.rs
# check-all sources: tools/ui-scripts/sketch-polygon-body-snaps.mitcad-ui tools/ui-scripts/sketch-polygon-body-snaps.json
# Circumscribed Polygon and Inscribed Polygon centred on body geometry that
# needs a new linked projection finish without a crash (mitcad#3053, GitHub
# mitcad/Mitcad#1060), through the real UI on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-polygon-body-snaps.json: a 60 x 40 x 20 block and
# a cylinder whose top cap lies in the block's top face's plane, Sketch2 on
# that face): centres on the cap circle's centre, a block corner, a block
# edge's middle and a block edge are each held on their new projection; a
# centre on an existing projection and a free one still place their polygon;
# the first polygon's centre follows the cylinder when it moves. The steps
# are tools/ui-scripts/sketch-polygon-body-snaps.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-polygon-body-snaps-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-polygon-body-snaps.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-polygon-body-snaps.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-polygon-body-snaps.json" --save "$work/design.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/design.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch polygon body snaps driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log ', the projected center of E{' 'a polygon centre held on a projected circle centre'
ui_expect_log ', the projected corner V{' 'a polygon centre held on a projected block corner'
ui_expect_log 'TestDriver: done' 'polygons centred on new projections, an existing one and a free point'
ui_finish 'UI sketch polygon body snaps'
