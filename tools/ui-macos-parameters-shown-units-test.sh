#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParameterSort.cpp app/framework/FormulaEditor.cpp tools/cli
# check-all sources: tools/ui-scripts/parameters-shown-units.mitcad-ui tools/ui-scripts/parameters-shown-units.json
# Edit Parameters' Expression and Value cells without the unit the Unit
# column says (mitcad#2672): the shared input script
# tools/ui-scripts/parameters-shown-units.mitcad-ui of
# tools/ui-parameters-shown-units-test.sh in the Qt frontend, on the design
# that mitcad-cli makes (tools/ui-scripts/parameters-shown-units.json): a
# saved bare 10 and a saved 10 mm both show 10; 1 in keeps its unit; Edit
# Formula… and the cell's editor hold the expression as saved.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-parameters-shown-units-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/parameters-shown-units.json" --save "$MITCAD_TEST_WORK/parameters-shown-units.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/parameters-shown-units.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app parameters-shown-units --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/parameters-shown-units.mitcad"
ui_expect_log '^Formula editor opened for parameter explicit with: 10 mm$' 'Edit Formula… holds the expression as saved'
ui_expect_log "^Expression editor of parameter explicit holds: 10 mm$" "the cell's editor holds the expression as saved"
ui_expect_log '^TestDriver: done' 'the cells show no unit the Unit column says'
ui_expect_no_log 'TestDriver: FAIL' 'no failed assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: Qt parameters shown units"
