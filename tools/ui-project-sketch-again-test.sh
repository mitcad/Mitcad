#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/browser/DocumentHost.hpp app/MainWindow.cpp
# check-all sources: app/commands/SketchCommands.cpp app/sketch/SketchModel.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/document/sketch_again.rs core/model-api/src/sketch_again.rs
# check-all sources: core/sketch/src/whole_again.rs tools/cli
# check-all sources: tools/ui-scripts/project-sketch-again.mitcad-ui tools/ui-scripts/project-sketch-again.json
# Project Sketch Again from the Timeline's and the Browser's menus
# (mitcad#4799, follow-up of mitcad#4678) through the real UI, in the
# Floating and the Docked layout: the shared input script
# tools/ui-scripts/project-sketch-again.mitcad-ui (also run by
# tools/ui-windows-project-sketch-again-test.ps1 and
# tools/ui-macos-project-sketch-again-test.sh) on the design mitcad-cli makes
# from tools/ui-scripts/project-sketch-again.json. Each menu opens sketch
# mode on the child component's sketch and starts the panel in it, which
# previews the four curves added to the parent's sketch; OK adds them, one
# Undo takes them back, Cancel changes nothing, and a sketch of another
# component picked as the replacement is refused in words.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-project-sketch-again-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-project-sketch-again.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/project-sketch-again.mitcad-ui
ui_start_display
for chrome in floating docked; do
  echo "--- $chrome"
  # A new design in a folder of its own for each layout.
  files=$work/$chrome
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files MITCAD_TEST_CHROME=$chrome
  "$cli" run "$here/ui-scripts/project-sketch-again.json" --save "$files/project-sketch-again.mitcad" \
    > "$files/cli.log" 2>&1 || { cat "$files/cli.log"; ui_fail "mitcad-cli: the design ($chrome)"; exit 1; }
  [ -f "$files/project-sketch-again.mitcad" ] || { ui_fail "the design was not made ($chrome)"; exit 1; }
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$files/project-sketch-again.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Project Sketch Again driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Project Sketch Again started in F2 (Sketch2) from a menu' \
    "the menus open sketch mode on the sketch and start the panel in it ($chrome)"
  ui_expect_log 'Projected sketch again' "OK adds the curves ($chrome)"
  ui_expect_log 'another component than the projected sketch' "a sketch of another component refused as the replacement ($chrome)"
  ui_expect_log 'TestDriver: done' "Project Sketch Again from the Timeline and the Browser ($chrome)"
done
ui_finish 'UI Project Sketch Again from the Timeline and the Browser'
