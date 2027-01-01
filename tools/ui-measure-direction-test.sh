#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/MeasureHistory.cpp app/MainWindowMeasureHistory.cpp
# check-all sources: app/framework/MeasureReadout.cpp app/framework/CommandSession.cpp app/framework/CommandSessionScript.cpp
# check-all sources: app/view/MeasureReadoutOverlay.cpp core/model-api/src/analysis.rs tools/cli
# check-all sources: tools/ui-scripts/measure-direction.mitcad-ui tools/ui-scripts/measure-direction.json
# Measure's Direction (mitcad#8215, GitHub mitcad/Mitcad#2200) through the
# real UI, in the Floating and the Docked layout: the input script
# tools/ui-scripts/measure-direction.mitcad-ui on the design mitcad-cli makes of
# tools/ui-scripts/measure-direction.json, a box turned 30 degrees about Z.
# Between two of its corners the distance along its long edge, then along its
# long side's normal, in the row Along direction, the view's callout and the
# History; Direction kept by a click on empty space and by Ctrl + click,
# shown again with its History row, cleared by its x; the same with Points on
# Faces and with Sketch Curves and Points. No input's label and no result row
# is clipped at the panel's default width.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-measure-direction-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-measure-direction.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/measure-direction.mitcad-ui
"$cli" run "$here/ui-scripts/measure-direction.json" --save "$work/direction.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display

# direction NAME [app arguments]: the script's steps in one layout.
direction() {
  local name=$1 cut
  shift
  echo "=== Measure Direction, $name"
  ui_start_app --ui=qt --no-mcp --open "$work/direction.mitcad" "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$name: the Measure Direction driver timed out"
  wait "$UI_RUNNER" ||
    ui_fail "$name: the Measure Direction driver failed: $(grep -E 'TestDriver|^Panel Measure result|^Measure( |:)' "$UI_LOG" | tail -12)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: the distance along an edge, a face's normal and a sketch line"
  ui_expect_log 'Panel Measure inputs: none clipped' "$name: the inputs' labels whole"
  cut=$(grep -E '^Panel Measure inputs clipped: |^Panel Measure result: .*, cut: ' "$UI_LOG" | tail -1)
  [ -z "$cut" ] || ui_fail "$name: a label or a row is clipped: $cut"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  direction "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  direction "Docked" --chrome=docked
fi
ui_finish 'UI Measure along a Direction'
