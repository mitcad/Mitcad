#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/sheet core/model-leaves/src/sheet tools/cli
# check-all sources: tools/ui-scripts/sheet-contour-options.mitcad-ui tools/ui-scripts/sheet-contour-options.json
# Contour Flange's panel without an edge (mitcad#3317, mitcad#3430) through
# the real UI in the Floating and the Docked layout: the input script
# tools/ui-scripts/sheet-contour-options.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sheet-contour-options.json: sheet rules
# and an open two-line section). Wall Location (Side 1, Center, Side 2),
# Direction (One Side, Two Sides with Distance 2, Symmetric), Operation New
# Component and Own Bend Radius; the Distance and Distance 2 arrows start
# on the section's longest line and dragged change the distances the sheet
# is made with; the contour edited loads its options.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-contour-options-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-contour-options.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-contour-options.mitcad-ui
design=$work/sheet-contour-options.mitcad
"$cli" run "$here/ui-scripts/sheet-contour-options.json" --save "$design" || exit 1
ui_start_display

# options NAME [app arguments]: the script's steps in one layout.
options() {
  local name=$1
  shift
  echo "=== Contour Flange options, $name"
  ui_start_app --ui=qt --no-mcp --open "$design" "$@"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Contour Flange options driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Manipulator Contour Flange distance dragged to' "$name: the Distance arrow dragged"
  ui_expect_log 'Manipulator Contour Flange distance2 dragged to' "$name: the Distance 2 arrow dragged"
  ui_expect_log 'wall center, two_sides' "$name: a centred sheet on two sides"
  ui_expect_log 'wall side2, symmetric, new component' "$name: Side 2, symmetric, in a new component"
  ui_expect_log 'TestDriver: done' "$name: the options made through the panel"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  options "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  options "Docked" --chrome=docked
fi
ui_finish 'UI sheet contour options'
