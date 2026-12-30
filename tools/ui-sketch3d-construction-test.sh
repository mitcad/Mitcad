#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/Sketch3dEditing.cpp app/sketch/Sketch3dController.hpp app/sketch/Sketch3dTools.cpp
# check-all sources: app/sketch/KeepSelection.cpp app/MainWindow.cpp app/MainWindowSketch3d.cpp
# check-all sources: tools/ui-scripts/sketch3d-construction.mitcad-ui tools/ui-scripts/sketch3d-construction.json
# check-all sources: tools/cli core/sketch core/model-api
# Construction (X) on the selected curves of a 3D sketch (mitcad#5957, MitCad
# Cloud report 2299) through the real UI, the input script
# tools/ui-scripts/sketch3d-construction.mitcad-ui: with five lines of
# 3DSketch1 selected and no tool running, X makes them construction curves
# in one undo step and leaves the fitted spline through the same points
# ordinary; Construction again makes them ordinary; Undo brings them back;
# Keep Selection off clears the selection afterwards; with nothing selected
# X turns the mode for new geometry over and the hint says so. Run on the
# design mitcad-cli makes (tools/ui-scripts/sketch3d-construction.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch3d-construction-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch3d-construction.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

"$cli" run "$here/ui-scripts/sketch3d-construction.json" --save "$work/made.mitcad" || exit 1

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch3d-construction.mitcad-ui
ui_start_display
name=made
echo "--- $name design"
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/$name.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the 3D sketch Construction driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$name: the driver failed"; exit 1; }
UI_RUNNER=""
ui_expect_log '3D sketch edit construction on c' "$name: X made the selected lines construction curves"
ui_expect_log '3D sketch edit construction off c' "$name: Construction again made them ordinary"
ui_expect_log 'Undo: Construction in 3DSketch1' "$name: Undo brought the construction lines back"
ui_expect_log '3D sketch Construction: the selection is cleared (Keep selection off)' \
  "$name: Keep Selection off cleared the selection"
ui_expect_log '3D sketch Construction hint: New geometry is construction geometry (X).' \
  "$name: with nothing selected X turned the mode on and said so"
ui_expect_log '3D sketch Construction hint: New geometry is normal geometry (X).' \
  "$name: X again turned it off and said so"
ui_expect_log 'TestDriver: done' "$name: the script ran to its end"
cp -f "$UI_LOG" "$work/$name.log"
ui_finish 'UI 3D sketch Construction (X) on selected curves'
