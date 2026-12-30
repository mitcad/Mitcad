#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/EditTools.cpp app/sketch/OffsetPoints.cpp app/sketch/SketchController.cpp
# check-all sources: app/sketch/DrawTools.cpp app/sketch/SketchModel.cpp app/sketch/OffsetPointPick.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-offset-held-picks.mitcad-ui tools/ui-scripts/sketch-offset-held-picks.json
# Constraints and dimensions on a line's end that is held on an ellipse's
# derived offset (mitcad#6424, GitHub mitcad/Mitcad#1898): the input script
# tools/ui-scripts/sketch-offset-held-picks.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-offset-held-picks.json). The
# offset's computed point and the line's own one lie at one place: Symmetry,
# Horizontal/Vertical and Sketch Dimension take the line's, by clicks and
# from a selection made first; Coincident the one it needs; with the
# computed point alone the refusal stays.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-offset-held-picks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-offset-held-picks.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$work}

# run_script script design: the input script on the design, to its end.
run_script() {
  export MITCAD_TEST_INPUT=$1
  ui_start_app --ui=qt --no-mcp --chrome=floating --open "$2"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch offset end picks driver timed out'; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

"$cli" run "$here/ui-scripts/sketch-offset-held-picks.json" --save "$work/offset-end-picks.mitcad" || exit 1
ui_start_display

echo "--- A line's end held on an ellipse's offset"
run_script "$here/ui-scripts/sketch-offset-held-picks.mitcad-ui" "$work/offset-end-picks.mitcad"
# The script waits for each step's log line and checks the model; the lines
# below name the steps.
ui_expect_log 'Status error: Symmetry not added: ' 'the computed point alone is refused and says why'
ui_expect_log ', p7' "Symmetry takes the line's own end where the offset has one too"
ui_expect_log 'Added constraint horizontal_points ' 'Horizontal/Vertical takes it too'
ui_expect_log ' = 24 mm' 'Sketch Dimension takes it by clicks'
ui_expect_log ' = 23 mm' 'and from the selection made first'
ui_expect_log ', c15' "Coincident with a line takes the line's own end"
ui_expect_log ', p12' "Coincident with a point holds it on the offset's end"
ui_expect_log 'TestDriver: done' 'the picks, the model checks, undo and redo ran'

ui_finish "UI constraints on a line's end held on an offset"
