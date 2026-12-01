#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParametersDialog.hpp
# check-all sources: app/browser/ParameterSort.cpp app/framework/FormulaEditor.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/expr/src/ast.rs core/expr/src/table.rs core/model-api/src/lib.rs core/model-api/src/limits.rs
# check-all sources: tools/ui-scripts/parameters-shown-units.mitcad-ui tools/ui-scripts/parameters-shown-units.json
# Edit Parameters' Expression and Value cells without the unit the Unit
# column says (mitcad#2672, GitHub mitcad/Mitcad#709) through the real UI,
# the shared input script tools/ui-scripts/parameters-shown-units.mitcad-ui
# (also run by the Windows and macOS wrappers) on the design that
# mitcad-cli makes (tools/ui-scripts/parameters-shown-units.json):
#   - a saved bare 10 and a saved 10 mm in millimetres both show 10 in
#     Expression and Value; 1 in shows 1 in and 25.4, a formula as
#     written, a limited value both numbers and its mark;
#   - Edit Formula… and the cell's editor hold the expression as saved
#     (10 mm), and Enter without a change sets nothing.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-parameters-shown-units-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-parameters-shown-units.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/parameters-shown-units.mitcad-ui
"$cli" run "$here/ui-scripts/parameters-shown-units.json" --save "$work/parameters-shown-units.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/parameters-shown-units.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the parameters shown units driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the parameters shown units driver failed'; exit 1; }
ui_expect_log 'Formula editor opened for parameter explicit with: 10 mm' 'Edit Formula holds the expression as saved'
ui_expect_log 'Expression editor of parameter explicit holds: 10 mm' "the cell's editor holds the expression as saved"
ui_expect_log 'TestDriver: done' 'the cells show no unit the Unit column says'
ui_finish 'UI Edit Parameters: Expression and Value without the unit the Unit column says'
