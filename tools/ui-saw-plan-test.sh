#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/saw/SawTools.cpp app/saw/ConvertSolidsDialog.cpp app/saw/SawPlanDialog.cpp app/saw/SawSavingsDialog.cpp app/drawings/SawPlanPanel.cpp app/MainWindowMake.cpp core/model/src/document/sheet_parts.rs core/model-api/src/plates.rs core/model-api/src/cut_sheets/saw.rs core/model-drawing/src/straight_cuts.rs core/model-drawing/src/saw_pages.rs app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/saw-plan.mitcad-ui tools/ui-scripts/saw-plan.json
# Saw plans (app/command-notes/saw-plan.md) through the real UI, the shared
# input script tools/ui-scripts/saw-plan.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/saw-plan.json).
# The plates among a design's solids are made sheet parts, laid out for
# straight cuts, laid out again after a change, their savings searched and
# the pages written as a PDF.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-saw-plan-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-saw-plan.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/saw-plan.mitcad-ui
design=$work/saw-plan.mitcad
"$cli" run "$here/ui-scripts/saw-plan.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'saw-plan driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Converted solids to sheet parts: 2, 0 failed' 'the plates were converted'
ui_expect_log 'Saw plan savings: 810: 1, 811: 1, 812: 2' 'the savings were searched'
ui_expect_log 'TestDriver: done' 'Saw plans: every step of the script'
ui_finish 'UI saw-plan'
