#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/TestDriver.cpp
# check-all sources: app/framework/TestDriverCommands.cpp app/framework/TestDriverModel.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-symmetry-center.mitcad-ui tools/ui-scripts/sketch-symmetry-center.json
# check-all sources: app/OcctViewer.cpp app/OcctViewerCubeNavigate.cpp
# Symmetry about a center point (mitcad#3394, GitHub mitcad/Mitcad#1137):
# the input script tools/ui-scripts/sketch-symmetry-center.mitcad-ui on a
# design that mitcad-cli makes (tools/ui-scripts/sketch-symmetry-center.json),
# in the Floating and the Docked layout. Symmetry (Shift+S) takes a point as
# its third pick: an end of each of two lines and the origin, twice, keep
# both end pairs opposite about the origin; a circle as the third pick is
# refused with its reason; two circles selected first are its first picks
# and one click on the origin adds the constraint, which Undo takes back
# and Redo makes again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-symmetry-center-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-sketch-symmetry-center.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$WORK}
# The script waits for its zoom out's glide to end (mitcad#3926): smooth
# zoom on, whatever the machine's reduced-motion setting says.
export MITCAD_REDUCED_MOTION=0
export MITCAD_TEST_INPUT=$WORK/workflow.mitcad-ui
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-symmetry-center.mitcad-ui" > "$MITCAD_TEST_INPUT"
ui_start_display

# symmetry NAME [app arguments]: the script's steps in one layout, on a new
# copy of the fixture.
symmetry() {
  local name=$1
  shift
  echo "=== Symmetry about a center point, $name"
  "$CLI" run "$here/ui-scripts/sketch-symmetry-center.json" --save "$WORK/symmetry-$name.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$WORK/symmetry-$name.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the symmetry driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log ' on p3, p6, ' "$name: the first end pair about the origin"
  ui_expect_log ' on p4, p7, ' "$name: the second end pair about the origin"
  ui_expect_log 'Symmetry pick c14 refused: pick a line to mirror about or a point as the center' \
    "$name: a circle as the third pick says why"
  ui_expect_log 'Symmetry takes the selection as its picks: c10, c12' "$name: the circles selected first"
  ui_expect_log ' on c10, c12, ' "$name: the circles about the origin"
  ui_expect_log 'TestDriver: done' "$name: the picks, the model checks, undo and redo ran"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  symmetry "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  symmetry "Docked" --chrome=docked
fi
ui_finish 'UI sketch Symmetry about a center point'
