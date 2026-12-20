#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_select.rs core/drafting/src/quick_select.rs core/drafting/src/quick_select core/drafting/src/command/select_cmds.rs core/drafting/src/command/line.rs
# check-all sources: tools/ui-scripts/drafting-quick-select.mitcad-ui tools/ui-scripts/drafting-quick-select.json
# 2D drafting Quick Select and Select Similar (mitcad#5216) through the
# real UI, the shared input script
# tools/ui-scripts/drafting-quick-select.mitcad-ui (also run by
# tools/ui-windows-drafting-quick-select-test.ps1 and
# tools/ui-macos-drafting-quick-select-test.sh) on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-quick-select.json): Quick
# Select of the circles on one layer, Select Similar from one block
# reference, Erase taking them each time.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-quick-select-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-quick-select.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-quick-select.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-quick-select.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 750); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting quick select driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing opened: D1 Drawing1' 'the drawing opened'
ui_expect_log 'Quick Select found 2 entities' 'the circles on one layer selected'
ui_expect_log 'Select Similar found 2 entities' 'the references of one block selected'
ui_expect_log '"undo":"Erase in the model space of Drawing1"' 'what was found erased'
ui_expect_log 'TestDriver: done' 'the other circle and block reference kept'
ui_finish 'UI drafting Quick Select and Select Similar'
