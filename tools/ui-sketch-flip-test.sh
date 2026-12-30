#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchPalette.cpp app/sketch/SketchPalette.hpp app/sketch/SketchController.cpp
# check-all sources: app/commands/SketchPlaneCommands.cpp app/OcctViewer.cpp tools/cli
# check-all sources: core/model/src/document/sketch_plane.rs core/sketch/src/placement.rs core/model-api/src/sketch_plane.rs
# check-all sources: tools/ui-scripts/sketch-flip.mitcad-ui tools/ui-scripts/sketch-flip.json
# The Sketch Palette's Flip Sketch (mitcad#6971, GitHub mitcad/Mitcad#1980)
# through the real UI, the input script tools/ui-scripts/sketch-flip.mitcad-ui
# on a design that mitcad-cli makes (tools/ui-scripts/sketch-flip.json), in
# the Floating and the Docked layout (their buttons are different widgets):
# a sketch on a Plane Along Path at a bar's end opens looking out of the
# bar; one click turns it over and the view looks at the bar's end face, a
# second click turns it back, Undo takes one click back; Redefine Sketch
# Plane's Flip is the same state and Look At follows it; on a cylinder's
# side the button is disabled with the reason.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-flip-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-flip.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-flip.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-flip.json" --save "$work/flip.mitcad" || exit 1
ui_start_display

# run_layout <layout>: the steps on a fresh copy of the design.
run_layout() {
  cp "$work/flip.mitcad" "$work/flip-$1.mitcad"
  ui_start_app --ui=qt --no-mcp "--chrome=$1" --open "$work/flip-$1.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Flip Sketch driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "Flip Sketch turns the sketch and the view over and back, Undo, Redefine's Flip, a curved face ($1)"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI Flip Sketch'
