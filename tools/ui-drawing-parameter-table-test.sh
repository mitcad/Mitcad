#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_annotations/parameter_table.rs
# check-all sources: core/model/src/drawing/parameter_table_def.rs app/resources/layout/default.json
# check-all sources: tools/ui-scripts/drawing-parameter-table.mitcad-ui tools/ui-scripts/drawing-parameter-table.json
# Parameter Table (mitcad#8220) through the real UI, the input script
# tools/ui-scripts/drawing-parameter-table.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-parameter-table.json: three user
# parameters and an empty sheet): the tool from the Tables group with Rows
# set to Chosen and two parameters checked, a click on the sheet, and the
# table's rows changed in its panel; each one undo step. Then a second table
# after a checked parameter was renamed.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-parameter-table-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-parameter-table.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-parameter-table.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-parameter-table.json" --save "$work/parameters.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/parameters.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'parameter table driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing option parameters: length, material' 'two parameters checked in the tool'"'"'s options'
ui_expect_log 'Drawing annotations drawn: 1 = length 120 mm; material S235' 'the table of the two chosen parameters'
ui_expect_log 'TestDriver: done' 'the script ran to its end'
ui_finish 'UI drawing parameter table'
