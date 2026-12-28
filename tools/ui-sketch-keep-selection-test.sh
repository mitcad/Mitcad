#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/commands/SketchConstraintKeys.hpp app/sketch
# check-all sources: app/framework/CommandRegistry.cpp app/framework/TestDriver.cpp core/sketch tools/cli
# The selection kept across constraint commands (mitcad#3232, GitHub
# mitcad/Mitcad#844), the shared input script
# tools/ui-scripts/sketch-keep-selection.mitcad-ui (also run by
# tools/ui-windows-sketch-keep-selection-test.ps1), in the Floating and the
# Docked layout: one selected line made vertical (Shift+V), construction
# (X) and tangent to an arc (Shift+T and one click on the arc), selected
# throughout and after; two selected lines made vertical from the command
# and made construction together; two joined curve ends leave the kept
# point selected once; Esc and a click on empty space clear the selection;
# a cancelled constraint and click-first constraints behave as before.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-keep-selection-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-sketch-keep-selection.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$WORK/workflow.mitcad-ui
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-keep-selection.mitcad-ui" > "$MITCAD_TEST_INPUT"
ui_start_display

# keep NAME [app arguments]: the script's steps in one layout, on a new
# copy of the fixture.
keep() {
  local name=$1
  shift
  echo "=== Kept selection, $name"
  "$CLI" run "$here/ui-scripts/sketch-keep-selection.json" --save "$WORK/keep-$name.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$WORK/keep-$name.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the kept selection driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$name: one selection through Horizontal/Vertical, Construction and Tangent; several lines; a merged point"
}

keep "Floating" --chrome=floating
if ui_layout_part docked; then
  keep "Docked" --chrome=docked
fi
ui_finish 'UI sketch kept selection'
