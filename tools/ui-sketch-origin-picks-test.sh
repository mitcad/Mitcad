#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindowContextMenu.cpp app/sketch/SketchOrigin.cpp
# check-all sources: app/commands/SketchPlaneCommands.cpp app/commands/SketchCommands.cpp app/sketch/SketchController.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/sketch/src/origin.rs core/model/src/features/sketch.rs core/model/src/document/sketch_plane.rs
# check-all sources: tools/ui-scripts/sketch-origin-picks.mitcad-ui tools/ui-scripts/sketch-origin-picks.json
# A sketch's origin chosen on its plane (mitcad#3445, follow-up of
# mitcad#3204) through the real UI: the shared input script
# tools/ui-scripts/sketch-origin-picks.mitcad-ui (also run by
# tools/ui-windows-sketch-origin-picks-test.ps1) on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-origin-picks.json): a block
# whose top face lies away from the design's origin, a hole through it.
# Create Sketch with the face and a corner selected starts the sketch at
# the corner, with the face and the hole's rim at the rim's center; Create
# Sketch at Face Center from the face's context menu at the face's center,
# where the sketch's Mirror about its y axis and Circular Pattern's default
# center work; Redefine Sketch Plane's Face Center on and off and an Origin
# picked on the face (the rim, then a corner) move the previewed origin
# there, the picks going to Origin, not Plane; in the Floating layout and
# in the Docked one.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-origin-picks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-origin-picks.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-origin-picks.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-origin-picks.json" --save "$work/sketch-origin-picks.mitcad" || exit 1
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  export MITCAD_TEST_WORK=$work/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  cp "$work/sketch-origin-picks.mitcad" "$MITCAD_TEST_WORK/sketch-origin-picks.mitcad"
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$MITCAD_TEST_WORK/sketch-origin-picks.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch origin picks driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Create Sketch origin {"body":"F1.b0","vertex":"V{' "$layout: the face and a corner start the sketch at the corner"
  ui_expect_log 'Create Sketch origin {"body":"F1.b0","edge":"E{' "$layout: the face and the hole's rim start the sketch at its center"
  ui_expect_log 'Create Sketch origin face_center' "$layout: Create Sketch at Face Center"
  ui_expect_log 'Mirrored 1 object(s) about the y axis' "$layout: Mirror about the sketch's y axis"
  ui_expect_log 'Circular pattern of 1 object(s), 3 in all' "$layout: Circular Pattern about the sketch's origin"
  ui_expect_log 'Redefined the plane of Sketch1: the same plane' "$layout: Redefine Sketch Plane kept the plane, the origin moved"
  started=$(grep -cE '^Sketch started on ' "$UI_LOG")
  [ "$started" = 3 ] || ui_fail "$layout: $started sketches started, wanted 3"
  echo "ok   $layout: three sketches started, one per Create Sketch"
  ui_expect_log 'TestDriver: done' "$layout: every origin was where it was chosen"
done
ui_finish 'UI sketch origin picks'
