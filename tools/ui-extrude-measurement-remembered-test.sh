#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/RememberedValues.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/extrude-measurement-remembered.mitcad-ui tools/ui-scripts/extrude-measurement-remembered.json
# Extrude's remembered Measurement (mitcad#4294, GitHub mitcad/Mitcad#1442)
# through the real UI, the input script
# tools/ui-scripts/extrude-measurement-remembered.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/extrude-measurement-remembered.json): a
# new symmetric Extrude at Whole Length, OK; a new Extrude with Symmetric
# shows Whole Length, and Cancel keeps nothing; the earlier Half Length
# extrusion edited loads its own Half Length; an edit's OK keeps nothing.
#
# Runs headless on Xvfb (see ui-test-lib.sh), with the remembered values on
# (the library turns them off) in the run's own settings.
# Usage: tools/ui-extrude-measurement-remembered-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-extrude-measurement-remembered.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/extrude-measurement-remembered.mitcad-ui
export MITCAD_REMEMBER_PANEL_VALUES=1
design=$work/extrude-measurement-remembered.mitcad
"$cli" run "$here/ui-scripts/extrude-measurement-remembered.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'extrude measurement remembered driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Added Extrude as F5' 'the symmetric extrusion at Whole Length was added'
ui_expect_log 'Panel Extrude measurement: remembered whole' 'a new Extrude started with the last OK'"'"'s Measurement'
ui_expect_log 'Edited F5' 'the new extrusion was edited'
ui_expect_log 'TestDriver: done' 'a new Extrude starts with the last OK'"'"'s Measurement, an edit loads its own, Cancel and an edit keep nothing'
ui_finish 'UI Extrude remembered Measurement'
