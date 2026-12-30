#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchAirfoilCommands.cpp app/commands/AirfoilInputs.cpp app/sketch app/MainWindow.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandSession.cpp core/sketch core/model-api/src/sketch_airfoils.rs
# check-all sources: core/model-api/src/airfoil_profile.rs tools/cli tools/ui-scripts/sketch-airfoil.mitcad-ui tools/ui-scripts/sketch-airfoil.json
# Airfoil and Edit Airfoil (mitcad#6184), the shared input script
# tools/ui-scripts/sketch-airfoil.mitcad-ui, in the Floating and the Docked
# layout: a NACA 2412 of named values previewed, cancelled without a trace,
# made, undone and redone, a parameter outside the sketch and the profile
# following its chord, then edited by a double-click, cancelled and given
# another thickness and a sharp trailing edge.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-airfoil-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-airfoil.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
ui_start_display

# airfoil NAME [app arguments]: the script's steps in one layout, on a
# design of its own.
airfoil() {
  local name=$1
  shift
  echo "=== Airfoil and Edit Airfoil, $name"
  export MITCAD_TEST_WORK=$work/$name
  mkdir -p "$MITCAD_TEST_WORK"
  export MITCAD_TEST_INPUT=$MITCAD_TEST_WORK/workflow.mitcad-ui
  sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
    "$here/ui-scripts/sketch-airfoil.mitcad-ui" > "$MITCAD_TEST_INPUT"
  "$cli" run "$here/ui-scripts/sketch-airfoil.json" --save "$MITCAD_TEST_WORK/airfoil.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$MITCAD_TEST_WORK/airfoil.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the sketch airfoil driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: an airfoil made of named values, followed, reopened and edited"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  airfoil "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  airfoil "Docked" --chrome=docked
fi
ui_finish 'UI sketch Airfoil and Edit Airfoil'
