#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp core/model/src/sheet/pick.rs core/model/src/sheet/folded/mod.rs
# check-all sources: core/model-base/src/sheet_charts.rs app/framework/CommandSession.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sheet-flange-beside-partial.mitcad-ui tools/ui-scripts/sheet-flange-beside-partial.json
# A Flange on each free stretch of an edge beside a partial flange, picked
# in the view, and an edit that keeps its stretch until the edge is picked
# again (mitcad#3752, a follow-up of mitcad#3726), through the real UI: the
# shared input script tools/ui-scripts/sheet-flange-beside-partial.mitcad-ui
# (also run by tools/ui-windows-sheet-flange-beside-partial-test.ps1 and
# tools/ui-macos-sheet-flange-beside-partial-test.sh) on a design that
# mitcad-cli makes (tools/ui-scripts/sheet-flange-beside-partial.json): a
# sheet whose Contour Flange covers the middle of an edge. A Flange picked
# on the stretch on one side builds there; edited, it keeps that stretch;
# edited with the edge picked again on the other side, it moves there; a
# second Flange then builds on the first stretch.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-flange-beside-partial-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sheet-flange-beside-partial.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-flange-beside-partial.mitcad-ui
design=$work/sheet-flange-beside-partial.mitcad
"$cli" run "$here/ui-scripts/sheet-flange-beside-partial.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet flange beside a partial flange driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Added Flange as F6' 'the Flange on the stretch on one side was added'
ui_expect_log 'Edited F6' 'the Flange was edited'
ui_expect_log 'Added Flange as F7' 'a second Flange was added on the stretch freed again'
ui_expect_log 'TestDriver: done' 'each stretch beside the contour flange picked in the view, kept on edit until picked again'
ui_finish 'UI sheet flange beside a partial flange'
