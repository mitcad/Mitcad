#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/hatch core/drafting/src/command core/model/src/document/drawings.rs
# check-all sources: tools/ui-scripts/drafting-hatch.mitcad-ui tools/ui-scripts/drafting-hatch.json tools/ui-scripts/drafting-hatch.pat
# 2D drafting hatch by a picked point (mitcad#4746) through the real UI,
# the shared input script tools/ui-scripts/drafting-hatch.mitcad-ui (also
# run by tools/ui-windows-drafting-hatch-test.ps1 and
# tools/ui-macos-drafting-hatch-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-hatch.json: Drawing1 with one A3 sheet,
# a rectangle with a circle in its paper space): Hatch typed by its alias,
# a click outside refused, a click between the rectangle and the circle
# hatching the rectangle with the circle as its island, as one undo step;
# then the circle hatched with a pattern of the user's own pattern file
# (tools/ui-scripts/drafting-hatch.pat, mitcad#5015).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-hatch-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-hatch.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-hatch.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-hatch.mitcad-ui
# The user's own pattern file (mitcad#5015).
export MITCAD_DRAFTING_PATTERNS=$here/ui-scripts/drafting-hatch.pat
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting hatch driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"command":"hatch"' 'Hatch started by its alias'
ui_expect_log '"undo":"Hatch in the paper space of Sheet1 of Drawing1"' 'the hatch made as one undo step'
ui_expect_log 'Drafting hatch patterns: TESTGRID' "the user's pattern file read"
ui_expect_log 'TestDriver: done' 'the sheet took the hatch'
ui_finish 'UI drafting hatch'
