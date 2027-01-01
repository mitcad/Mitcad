#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp app/view/ViewController.cpp
# check-all sources: app/view/PreferencesRestore.cpp app/MainWindow.cpp app/OcctViewer.cpp app/OcctViewer.hpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverViewCamera.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-create-fit.mitcad-ui tools/ui-scripts/sketch-create-fit.json
# Preferences › Sketch › Apply Fit on sketch creation (mitcad#8197) through
# the real UI, on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-create-fit.json: a component centered on the global
# origin and a second one beside it): a new sketch on a face or a plane opens
# framed as the Fit command frames it, also the isolated body and with another
# Fit zoom; Edit Sketch keeps its own choice; Finish Sketch, Cancel Sketch and
# a sketch left at once give back the view before it; Restore Defaults; in the
# Floating layout and in the Docked one.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-create-fit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-create-fit.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-create-fit.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-create-fit.json" --save "$work/sketch-create-fit.mitcad" || exit 1
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  export MITCAD_TEST_WORK=$work/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  cp "$work/sketch-create-fit.mitcad" "$MITCAD_TEST_WORK/sketch-create-fit.mitcad"
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$MITCAD_TEST_WORK/sketch-create-fit.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch create fit driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'New sketch: view fitted (zoom 100%)' "$layout: a new sketch opened as Fit frames it"
  ui_expect_log 'New sketch: view fitted (zoom 50%)' "$layout: and by Fit zoom"
  ui_expect_log 'TestDriver: done' "$layout: Fit after it changed nothing, the view before came back"
done
ui_finish 'UI sketch create fit'
