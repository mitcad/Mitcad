#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindow.hpp app/MainWindowSketchCancel.cpp app/MainWindowSketch3d.cpp
# check-all sources: app/sketch/SketchPreferences.cpp app/view/ViewController.cpp app/OcctViewer.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-hide-planes.mitcad-ui tools/ui-scripts/sketch-hide-planes.json
# Planes hidden while a sketch is edited (mitcad#3315, GitHub
# mitcad/Mitcad#1118) through the real UI: the shared input script
# tools/ui-scripts/sketch-hide-planes.mitcad-ui (also run by
# tools/ui-windows-sketch-hide-planes-test.ps1) on a design that mitcad-cli
# makes (tools/ui-scripts/sketch-hide-planes.json). Create Sketch's plane
# pick shows the origin planes; the open sketch draws neither the origin
# planes nor the construction plane, and keeps the origin's axes and point,
# the construction axis and its own origin and axes; Finish Sketch, Cancel
# Sketch and Esc draw the planes again. Edit Sketch hides them too. A 3D
# sketch keeps them and takes the construction plane in Symmetric's plane
# step. Preferences › Sketch › Hide planes while sketching turned off with a
# sketch open draws them at once; a new sketch then keeps them, and its
# plane pick marks the construction plane under the pointer. No light bulb
# changes.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-hide-planes-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-hide-planes.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-hide-planes.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-hide-planes.json" --save "$work/planes.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/planes.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch hide planes driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'View origin drawn: planes none; axes x, y, z; point origin' \
  "an open sketch draws the origin's axes and point, not its planes"
ui_expect_log 'Construction shown: Axis1' 'an open sketch keeps the construction axis, not the plane'
ui_expect_log 'Sketch cancelled: ' 'Cancel Sketch draws the planes again'
ui_expect_log 'Esc: ' 'Esc draws the planes again'
ui_expect_log '3D sketch edit symmetric about {"construction":"F1"}: done' \
  "a 3D sketch takes the construction plane in its plane step"
ui_expect_log 'Preferences: hide planes while sketching off' 'the preference turned off with a sketch open'
ui_expect_log 'View plane hover cue: plane F1' "Create Sketch's plane pick marks the construction plane"
ui_expect_log 'TestDriver: done' 'the planes are hidden while a sketch is edited and shown again after it'
ui_finish 'UI sketch hide planes'
