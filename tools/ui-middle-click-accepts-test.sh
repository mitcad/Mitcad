#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/MainWindow.cpp app/MainWindow.hpp
# check-all sources: app/view/Navigation.hpp app/view/NavigationPreferences.hpp app/view/MiddleHomeClick.hpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/DrawTools.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/middle-click-accepts.mitcad-ui tools/ui-scripts/middle-click-accepts.json
# Middle click accepts (mitcad#4136, GitHub mitcad/Mitcad#1374) through the
# real UI, the input script tools/ui-scripts/middle-click-accepts.mitcad-ui
# on a design that mitcad-cli makes (tools/ui-scripts/middle-click-accepts.json),
# in the Floating and the Docked layout: turned on in Preferences ›
# Navigation, a still middle click ends a Fit Point Spline of three points as
# Enter does and the sketch stays open; in Extrude with Distance 10 mm a
# middle drag still pans and keeps the command open, a still middle click is
# OK, and a middle double-click adds the extrusion once and shows no home
# view; with the SW mapping a middle click outside commands still sets the
# orbit center; turned off, a middle click in Extrude does nothing as before.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-middle-click-accepts-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-middle-click-accepts.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/middle-click-accepts.mitcad-ui
ui_start_display

# accepts NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design in a folder of its own. The script ends with the
# preference off, as it starts.
accepts() {
  local name=$1
  shift
  echo "=== Middle click accepts, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/middle-click-accepts.json" --save "$files/sketches.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/sketches.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the middle click driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Middle click: Enter in the sketch tool' "$name: a middle click ends the Fit Point Spline"
  ui_expect_log 'Middle click: OK in Extrude' "$name: a middle click is Extrude's OK"
  ui_expect_log 'Orbit center set at ' "$name: the SW mapping's middle click outside commands"
  ui_expect_log 'View middle click accepts: off' "$name: turned off again"
  ui_expect_log 'TestDriver: done' "$name: a middle click accepts while on, as before while off"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  accepts "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  accepts "Docked" --chrome=docked
fi
ui_finish 'UI Middle click accepts'
