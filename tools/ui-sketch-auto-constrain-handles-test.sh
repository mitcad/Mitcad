#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/AutoConstrainCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp app/sketch/SketchController.cpp
# check-all sources: core/sketch/src/auto_constrain.rs core/sketch/src/solve.rs
# check-all sources: core/sketch/src/spline_handles.rs core/model-api/src/sketch_auto_constrain.rs
# check-all sources: tools/cli tools/ui-scripts/sketch-auto-constrain-handles.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-auto-constrain-handles.json
# Auto Constrain and Fit Point Spline tangent handles (mitcad#4567, GitHub
# mitcad/Mitcad#1597) through the real UI, in the Floating and the Docked
# layout, on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-auto-constrain-handles.json: a spline through
# fixed points, one handle level and one with a length): the preview adds
# the missing handle length and angle with the sketch fully constrained
# (and, since mitcad#4728, a length and an angle for each end's tangent),
# OK keeps it as one undo step, and Undo brings the 2 degrees of freedom
# back. The steps are tools/ui-scripts/sketch-auto-constrain-handles.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-auto-constrain-handles-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-auto-constrain-handles.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-auto-constrain-handles.mitcad-ui
ui_start_display

# handles NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design in a folder of its own.
handles() {
  local name=$1
  shift
  echo "=== Auto Constrain of spline handles, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/sketch-auto-constrain-handles.json" --save "$files/spline.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/spline.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Auto Constrain driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Preview Auto Constrain added: handle_angle 3, handle_length 3 (dof 0)' \
    "$name: the preview adds the missing handle length and angle"
  ui_expect_log 'Added Auto Constrain' "$name: OK kept Auto Constrain"
  ui_expect_log 'TestDriver: done' "$name: one undo step takes the handle dimensions back"
}

handles "Floating" --chrome=floating
if ui_layout_part docked; then
  handles "Docked" --chrome=docked
fi
ui_finish 'UI sketch Auto Constrain of spline handles'
