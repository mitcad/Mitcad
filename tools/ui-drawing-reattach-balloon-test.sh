#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_tables.rs
# check-all sources: tools/ui-scripts/drawing-reattach-balloon.mitcad-ui tools/ui-scripts/drawing-reattach-balloon.json
# A balloon re-attached to another component (mitcad#4574) through the
# real UI, the input script tools/ui-scripts/drawing-reattach-balloon.mitcad-ui
# on a design that mitcad-cli makes
# (tools/ui-scripts/drawing-reattach-balloon.json: two components in a top
# view with a Bill of Materials and a balloon on the first component):
# Re-attach... from its right-click menu, a click on the second component,
# and the balloon shows that component's item number, which the status
# bar says; one undo step takes it back. Since mitcad#5246 (a front view
# added): the hover during its Re-attach answers an edge, and a click on
# the front view moves it there, item 2, one undo step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-reattach-balloon-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-reattach-balloon.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-reattach-balloon.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-reattach-balloon.json" --save "$work/balloons.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/balloons.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'balloon re-attach driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing Re-attach: balloon 4 shows item 2' 'the balloon shows the new component'"'"'s number'
ui_expect_log 'Drawing Re-attach: annotation 4 moves to view 2' 'a balloon moves to another view'
ui_expect_log 'TestDriver: done' 'a balloon re-attached to another component and undone'
ui_finish 'UI drawing re-attach balloon'
