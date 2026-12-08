#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/annotations.rs core/model-api/src/drawing_annotations.rs
# check-all sources: core/model-drawing/src/annotate.rs core/model-drawing/src/compose.rs
# check-all sources: tools/ui-scripts/drawing-dimension-lines.mitcad-ui tools/ui-scripts/drawing-dimension-lines.json
# A drawing dimension's own texts on lines of their own (mitcad#3664,
# GitHub #1249) through the real UI, the shared input script
# tools/ui-scripts/drawing-dimension-lines.mitcad-ui (also run by
# tools/ui-windows-drawing-dimension-lines-test.ps1 and
# tools/ui-macos-drawing-dimension-lines-test.sh) on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-dimension-lines.json: a block
# with a .5 in hole through it, seen end on in a top view of an ASME inch
# drawing): Dimension on the hole writes its diameter; 2x typed into Text
# Before goes in front of it; Enter and THRU ALL typed into Text After put
# THRU ALL on a line of its own, undone and redone; a Replace Value of two
# lines, then cleared.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-dimension-lines-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-dimension-lines.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-dimension-lines.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-dimension-lines.json" --save "$work/holed.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/holed.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'dimension lines driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"type":"dimension"' 'the dimension asked for'
ui_expect_log 'Drawing panel dimension texts: before 2x, after \nTHRU ALL' 'THRU ALL on a line of its own'
ui_expect_log ' / THRU ALL' 'the label on two lines'
ui_expect_log 'TestDriver: done' 'the texts typed on lines of their own, undone, redone and replaced'
ui_finish 'UI drawing dimension lines'
