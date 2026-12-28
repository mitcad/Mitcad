#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/AutoConstrainCommands.cpp app/framework/TestDriver.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchModel.cpp
# check-all sources: core/sketch/src/auto_constrain.rs core/sketch/src/spline_tangents.rs
# check-all sources: core/sketch/src/solve.rs core/model-api/src/sketch_auto_constrain.rs
# check-all sources: tools/cli tools/ui-scripts/sketch-auto-constrain-held-handles.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-auto-constrain-held-handles.json
# Auto Constrain holds every Fit Point Spline tangent (mitcad#4728, cloud
# report #1880) through the real UI, in the Floating and the Docked layout,
# on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-auto-constrain-held-handles.json: a spline
# through fixed points, one with its own tangent, no handle relation):
# Auto Constrain adds a handle length and angle for each fit point as one
# undo step, a drag of a handle then is refused in words and leaves the
# tangent as it was, and Undo frees the handle again. The steps are
# tools/ui-scripts/sketch-auto-constrain-held-handles.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-auto-constrain-held-handles-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-auto-constrain-held-handles.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-auto-constrain-held-handles.mitcad-ui
ui_start_display

# held NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design in a folder of its own.
held() {
  local name=$1
  shift
  echo "=== Auto Constrain holds spline handles, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/sketch-auto-constrain-held-handles.json" --save "$files/spline.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/spline.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Auto Constrain driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Preview Auto Constrain added: handle_angle 4, handle_length 4 (dof 0)' \
    "$name: the preview holds every tangent"
  ui_expect_log 'Handle drag of c5 at p2 refused: ' "$name: the handle drag was refused"
  ui_expect_log 'Tangent handle of c5 at p2 did not change' "$name: the tangent stayed as it was"
  ui_expect_log 'TestDriver: done' "$name: one undo step takes the handle dimensions back"
}

held "Floating" --chrome=floating
if ui_layout_part docked; then
  held "Docked" --chrome=docked
fi
ui_finish 'UI sketch Auto Constrain holds spline handles'
