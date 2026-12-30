#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowJoints.cpp app/MainWindow.cpp app/framework/AppSettings.cpp
# check-all sources: app/framework/MessageBand.cpp app/view/ViewController.cpp app/OcctViewer.cpp
# check-all sources: app/framework/LengthUnits.cpp
# check-all sources: core/model/src/document/assembly_poses.rs core/model/src/document/joints.rs tools/cli
# check-all sources: core/model/src/document/pose_history.rs core/model-api/src/assembly_poses.rs
# check-all sources: tools/ui-scripts/drag-warning.mitcad-ui tools/ui-scripts/drag-warning.json
# check-all sources: tools/ui-scripts/drag-undo.mitcad-ui app/WindowManager.cpp
# Warn after dragging a component (mitcad#6028, GitHub mitcad/Mitcad#1863)
# through the real UI, the input script tools/ui-scripts/drag-warning.mitcad-ui,
# on three cylinders that mitcad-cli makes (tools/ui-scripts/drag-warning.json):
# with the preference off a pose and a kept slider drag post no warning; on,
# the pose's warning and its Reset Pose, a second drag's of the posed
# component and its Put Back, and the kept drag's warning and its Undo, each
# putting the component back where it was before the drag; and none after a
# drag released where it started.
# Then, in the Floating and the Docked layout, tools/ui-scripts/drag-undo.mitcad-ui
# (mitcad#7378, GitHub mitcad/Mitcad#2013): the pointer picks edges,
# vertices and faces of a component that drags and is the move cursor only
# during a drag, and Undo and Redo take the drags in the order they were
# made in among the design's edits, each design its own drags.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drag-warning-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drag-warning.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
# A 10 ms tick and a 60 ms settle after an input, in place of 50 and 250 ms at
# each step of the two scripts (mitcad#7669, as
# tools/ui-joint-face-offsets-test.sh): they wait for what each step logs and,
# before the first logged place, for the view's rest (view-frame-box,
# idle-pick-places), not for a time.
export MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
"$cli" run "$here/ui-scripts/drag-warning.json" --save "$work/drag-warning.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }
ui_start_display

# steps SCRIPT [app arguments]: the steps of one input script in an app of
# their own, on the saved design.
steps() {
  local script=$1
  shift
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script.mitcad-ui
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/drag-warning.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$script driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

steps drag-warning
ui_expect_log 'Posed Loose:1 by (' 'the loose component posed'
ui_expect_log 'Drag warning: Loose:1 moved ' 'the pose warned of with the preference on'
ui_expect_log 'Drag warning: Reset Pose of O3' 'Reset Pose pressed in the warning'
ui_expect_log 'Drag warning: Put Back of O3' 'Put Back pressed in the warning'
ui_expect_log 'Drag warning: none, nothing moved' 'no warning after a drag released where it started'
ui_expect_log 'Drag warning: Stem:1 moved ' 'the kept drag warned of with the preference on'
ui_expect_log 'Drag warning: Undo of Drag ' 'Undo pressed in the warning'
ui_expect_log 'TestDriver: done' 'the drag warning'
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "--- $layout"
  MITCAD_LOG_PICKS_ONLY='^Pick (edge|vertex|face) F[13][.]b0/' steps drag-undo --chrome="$layout"
  ui_expect_log 'TestDriver: done' "the pointer over components, and Undo and Redo of their drags ($layout)"
done
ui_finish 'UI warning after dragging a component'
