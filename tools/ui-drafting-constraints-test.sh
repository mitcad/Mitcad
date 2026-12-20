#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/constraint core/drafting/src/constraint.rs core/drafting/src/command core/model/src/document/drawings.rs core/model-api/src/drafting_constraints.rs
# check-all sources: tools/ui-scripts/drafting-constraints.mitcad-ui tools/ui-scripts/drafting-constraints.json app/sketch/ConstraintSymbolStrokes.hpp core/drafting/src/render core/drafting/src/render.rs core/model-api/src/drafting_view.rs
# 2D drafting constraints (mitcad#4753) through the real UI, the shared
# input script tools/ui-scripts/drafting-constraints.mitcad-ui (also run by
# tools/ui-windows-drafting-constraints-test.ps1 and
# tools/ui-macos-drafting-constraints-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-constraints.json: Drawing1 with one A3
# sheet, a slanted line in its paper space): Geometric Constraint typed by
# its alias levels the line clicked with Horizontal, Dimensional
# Constraint makes it 80 long as d1, each as one undo step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-constraints-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-constraints.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-constraints.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-constraints.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting constraints driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"command":"geometric_constraint"' 'Geometric Constraint started by its alias'
ui_expect_log '"undo":"Dimensional Constraint in the paper space of Sheet1 of Drawing1"' 'the dimensional constraint made as one undo step'
ui_expect_log 'Drafting sheet constraints: symbols: horizontal; dynamic: d1=80' 'the symbol and the value drawn on the sheet'
ui_expect_log 'Drafting sheet constraints: symbols: hidden; dynamic: hidden' 'Constraint Bar and Dynamic Constraint Display hid them'
ui_expect_log '"cmd":"drafting_edit_constraint"' 'the value edited in place'
ui_expect_log '"cmd":"drafting_delete_constraints"' 'the symbol picked and deleted'
ui_expect_log 'TestDriver: done' 'the sheet took the constraints'
ui_finish 'UI drafting constraints'
