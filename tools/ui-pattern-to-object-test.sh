#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PatternCommands.cpp app/commands/PatternOptions.cpp
# check-all sources: core/model/src/features/pattern.rs tools/cli
# check-all sources: tools/ui-scripts/pattern-to-object.mitcad-ui tools/ui-scripts/pattern-to-object.json
# check-all sources: tools/ui-scripts/pattern-to-object-check.json
# Rectangular Pattern, Distance Type To Object (mitcad#3316) through the
# real UI, the input script tools/ui-scripts/pattern-to-object.mitcad-ui on
# a 10 mm cube and a construction plane 100 mm above it that mitcad-cli
# makes (tools/ui-scripts/pattern-to-object.json): From the cube's top face
# picked in the view, To Object the plane in the Browser, 5 elements; the
# pattern made, edited with an offset, saved. mitcad-cli then checks the
# copies' places and that they follow the plane when it moves
# (tools/ui-scripts/pattern-to-object-check.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-pattern-to-object-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-pattern-to-object.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
design=$work/pattern-to-object.mitcad
"$cli" run "$here/ui-scripts/pattern-to-object.json" --save "$design" || exit 1
ui_start_display

export MITCAD_TEST_INPUT=$here/ui-scripts/pattern-to-object.mitcad-ui
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the driver failed or the application ended'; exit 1; }
UI_RUNNER=""
ui_expect_log 'Added Rectangular Pattern as F4' 'the pattern to the plane made'
ui_expect_log 'Editing F4 with Rectangular Pattern' 'the pattern to the plane edited'
ui_expect_log 'TestDriver: done' 'Rectangular Pattern To Object'
"$cli" run "$here/ui-scripts/pattern-to-object-check.json" --open "$design" > "$work/check.log" 2>&1 ||
  { cat "$work/check.log"; ui_fail 'the copies are not spread up to the plane'; exit 1; }
echo "ok   the copies spread up to the plane and follow it"
ui_finish 'UI Rectangular Pattern To Object'
