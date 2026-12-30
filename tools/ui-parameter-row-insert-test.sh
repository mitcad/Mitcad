#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParametersDialog.hpp
# check-all sources: app/framework/ParameterField.cpp app/framework/ParameterField.hpp
# check-all sources: app/framework/ParameterSuggest.cpp app/sketch/SketchController.cpp app/sketch/EditTools.cpp
# check-all sources: app/sketch/DrawTools.cpp app/MainWindowParameterEdits.cpp app/framework/TestDriverCommands.cpp
# check-all sources: tools/ui-scripts/parameter-row-insert.mitcad-ui tools/ui-scripts/parameter-row-insert.json
# check-all sources: tools/cli
# A parameter's row clicked in Edit Parameters goes into the sketch's value
# field (mitcad#4577, GitHub mitcad/Mitcad#1593) through the real UI, the
# input script tools/ui-scripts/parameter-row-insert.mitcad-ui on a design
# that mitcad-cli makes (tools/ui-scripts/parameter-row-insert.json), in the
# Floating and then the Docked layout:
#   - a placed diameter's value editor: Search narrows the rows to peg_od,
#     a click puts it in place of the selected value, the editor stays
#     open, Enter adds the diameter driven by peg_od itself (no parameter
#     of its own); peg_od changed later in the table; before that click, a
#     double-click on peg_od's Name opens its rename editor and inserts
#     nothing, the value's text kept (mitcad#4719);
#   - the Circle tool's Diameter: a grouped user parameter, ` / ` typed and
#     a number found by Search: peg_od / ratio; a model parameter (d1, a
#     length dimension of the design);
#   - an angle as a length's whole value is refused with its reason, the
#     field left as it was; with no value field waiting nothing goes in.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-parameter-row-insert-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-parameter-row-insert.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/parameter-row-insert.mitcad-ui
"$cli" run "$here/ui-scripts/parameter-row-insert.json" --save "$work/pegs.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design"; exit 1; }
ui_start_display

# run_layout floating|docked: the script in that layout, to its end, on a
# fresh copy of the design.
run_layout() {
  echo "--- $1"
  cp "$work/pegs.mitcad" "$work/$1.mitcad"
  ui_start_app --ui=qt --no-mcp --chrome="$1" --open "$work/$1.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the row insertion driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$1: the row insertion driver failed"; exit 1; }
  ui_expect_log 'Parameter row peg_od not inserted: a double-click' \
    "$1: a double-click on a row while the value waits inserts nothing"
  ui_expect_log 'Parameter row inserted peg_od into' "$1: Search and a click put peg_od into the placed diameter"
  ui_expect_log 'Parameter row inserted ratio into sketch diameter: peg_od / ratio' \
    "$1: a grouped parameter, an operand and a searched number in the Circle tool's Diameter"
  ui_expect_log 'Parameter row inserted d1 into sketch diameter: d1' "$1: a model parameter goes in"
  ui_expect_log 'Parameter row tilt refused for sketch diameter: An angle: this field takes a length' \
    "$1: an angle refused as a length's whole value"
  ui_expect_log 'TestDriver: done' "$1: parameters' rows into the sketch's value fields"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish "UI a parameter's row into a sketch value field"
