#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp app/resources/layout/default.json
# check-all sources: core/model/src/sheet core/model-leaves/src/sheet core/model/src/sheet.rs core/model/src/features core/model-leaves/src/features tools/cli
# check-all sources: tools/ui-scripts/sheet-extend.mitcad-ui tools/ui-scripts/sheet-extend.json
# The Extend command (mitcad#3117, GitHub #1057) through the real UI, the
# input script tools/ui-scripts/sheet-extend.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sheet-extend.json): a sheet's free side
# extended by the default distance, then opened in Extend and extended
# further, each with its volume.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-extend-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-extend.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-extend.mitcad-ui
design=$work/sheet-extend.mitcad
"$cli" run "$here/ui-scripts/sheet-extend.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet extend driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Added Extend as F4' 'the extend was added'
ui_expect_log 'Editing F4 with Extend' 'the extend opened in Extend'
ui_expect_log 'TestDriver: done' 'an edge extended, then extended further'
ui_finish 'UI sheet extend'
