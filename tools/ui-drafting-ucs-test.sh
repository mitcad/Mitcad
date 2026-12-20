#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_view.rs core/model-api/src/drafting_line.rs core/drafting/src/ucs.rs core/drafting/src/command
# check-all sources: tools/ui-scripts/drafting-ucs.mitcad-ui tools/ui-scripts/drafting-ucs.json
# User coordinate systems on the Model tab (mitcad#4902) through the real
# UI, the shared input script tools/ui-scripts/drafting-ucs.mitcad-ui (also
# run by tools/ui-windows-drafting-ucs-test.ps1 and
# tools/ui-macos-drafting-ucs-test.sh) on the design that mitcad-cli makes
# (tools/ui-scripts/drafting-ucs.json: Drawing1 with a line in its model
# space): the world's UCS icon, UCS by two points typed and the icon
# turned, Line's points typed in the UCS and with * in the world's, and
# UCS with Enter back to the world's, and the grid drawn in the UCS turned
# 30 degrees (mitcad#5015).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-ucs-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-ucs.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-ucs.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-ucs.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting UCS driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drafting UCS icon: ' 'the Model tab painted the UCS icon'
ui_expect_log 'UCS 50,20 at 90 degrees' 'UCS by two points turned the icon'
ui_expect_log 'Drafting grid: every 10 at 90 degrees' 'the grid turned with the UCS'
ui_expect_log 'Drafting grid: every 10 at 0 degrees' "the Model tab drew the grid on the world's axes"
ui_expect_log '"undo":"Line in the model space of Drawing1"' 'Line drew with points typed in the UCS'
ui_expect_log 'TestDriver: done' 'the Model tab took the UCS'
ui_finish 'UI drafting UCS'
