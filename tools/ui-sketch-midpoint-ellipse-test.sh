#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/TestDriver.cpp
# check-all sources: app/framework/TestDriverModel.cpp core/sketch core/model-api/src/sketch.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-midpoint-ellipse.mitcad-ui tools/ui-scripts/sketch-midpoint-ellipse.json
# Midpoint on an ellipse's and an elliptical arc's major-axis end and a
# construction line, clicked and selected first (mitcad#6369, GitHub
# mitcad/Mitcad#1896), and a notice that says why for each selection a
# constraint does not take: the input script
# tools/ui-scripts/sketch-midpoint-ellipse.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-midpoint-ellipse.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-midpoint-ellipse-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-sketch-midpoint-ellipse.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$WORK}
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-midpoint-ellipse.mitcad-ui
"$CLI" run "$here/ui-scripts/sketch-midpoint-ellipse.json" --save "$WORK/midpoint-ellipse.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$WORK/midpoint-ellipse.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch midpoint ellipse driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log ' on p2, c6' "Midpoint holds the ellipse's major-axis end at the construction line's middle"
ui_expect_log ' on p8, c14' "Midpoint holds the elliptical arc's major-axis end at the construction line's middle"
ui_expect_log 'TestDriver: done' 'the picks, the selections and the notices ran'
ui_finish 'UI sketch midpoint on an ellipse and refused selections'
