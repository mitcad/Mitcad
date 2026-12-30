#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/MainWindowSheet.cpp app/OcctViewer.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/sheet core/model-leaves/src/sheet core/model/src/sheet.rs core/model/src/features core/model-leaves/src/features tools/cli
# check-all sources: tools/ui-scripts/sheet-punch.mitcad-ui tools/ui-scripts/sheet-punch.json
# The Punch command (mitcad#3121, mitcad#3265) through the real UI, the input
# script tools/ui-scripts/sheet-punch.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/sheet-punch.json): dimples picked as the form at
# four sketch points of a plate's top face, the plate shown flat with the
# forms drawn formed, as footprints and as center marks, then the form
# changed to a component's.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-punch-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-punch.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-punch.mitcad-ui
design=$work/sheet-punch.mitcad
"$cli" run "$here/ui-scripts/sheet-punch.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet punch driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Added Punch as F9' 'the punch was added'
ui_expect_log 'Flat pattern forms shown: 8 curves (formed 1)' 'the dimples drawn formed on the Flat Pattern'
ui_expect_log 'Flat pattern forms shown: 4 curves (footprint 1)' 'the dimples drawn as footprints'
ui_expect_log 'Flat pattern forms shown: 8 curves (mark 1)' 'the dimples drawn as center marks'
ui_expect_log 'TestDriver: done' 'dimples, the three Flat Pattern drawings and a form of a component'
ui_finish 'UI sheet punch'
