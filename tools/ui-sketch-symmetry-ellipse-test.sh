#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-symmetry-ellipse.mitcad-ui tools/ui-scripts/sketch-symmetry-ellipse.json
# Symmetry of a line's two ends about a point of an ellipse (mitcad#6371,
# GitHub mitcad/Mitcad#1898): the input script
# tools/ui-scripts/sketch-symmetry-ellipse.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-symmetry-ellipse.json), three
# times the reported layout. The end of an ellipse's major axis and a point
# held on an elliptical arc are taken as the center and go to the line's
# middle; the ellipse itself as the third pick is refused and says why; a
# radius dimension that keeps the point off the middle is named and can be
# replaced.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-symmetry-ellipse-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-sketch-symmetry-ellipse.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$WORK}
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-symmetry-ellipse.mitcad-ui
"$CLI" run "$here/ui-scripts/sketch-symmetry-ellipse.json" --save "$WORK/symmetry-ellipse.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$WORK/symmetry-ellipse.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch symmetry ellipse driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log ' on p5, p6, p13' "Symmetry takes the end of an ellipse's major axis as its center"
ui_expect_log ' on p17, p18, p29' 'Symmetry takes a point held on an elliptical arc as its center'
ui_expect_log 'Symmetry pick c14 refused: pick a line to mirror about or a point as the center' \
  'the ellipse itself as the third pick says why'
ui_expect_log 'Status error: Symmetry not added: ' 'a blocked Symmetry says why on the status line'
ui_expect_log 'Sketch conflict replaced: k17 by ' 'Replace puts the Symmetry in the place of the radius dimension'
ui_expect_log 'TestDriver: done' 'the picks, the model checks, undo and redo ran'
ui_finish 'UI sketch Symmetry about a point of an ellipse'
