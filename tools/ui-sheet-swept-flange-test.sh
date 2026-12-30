#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/sheet core/model/src/features/sheet_swept_flange.rs
# check-all sources: core/model-base/src/sheet_swept.rs tools/cli
# check-all sources: tools/ui-scripts/sheet-swept-flange.mitcad-ui tools/ui-scripts/sheet-swept-flange.json
# Swept Flange through the real UI (mitcad#6670, GitHub #1785) in the
# Floating layout: the input script tools/ui-scripts/sheet-swept-flange.mitcad-ui
# on a design that mitcad-cli makes (tools/ui-scripts/sheet-swept-flange.json:
# the reported stepped plate and a profile at its edge's start). The profile
# and the three edges picked in the view, the preview and the status line
# following each; a transverse radius of its own refused and taken; the
# sheet's volume and its Flat Pattern's area; the flange edited.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-swept-flange-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-swept-flange.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-swept-flange.mitcad-ui
design=$work/sheet-swept-flange.mitcad
"$cli" run "$here/ui-scripts/sheet-swept-flange.json" --save "$design" || exit 1
ui_start_display

echo "=== Swept Flange along a stepped edge, Floating"
ui_start_app --ui=qt --no-mcp --open "$design" --chrome=floating
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the Swept Flange driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Command Swept Flange started' "the command started"
ui_expect_log 'too short for the bends' "the radius the step has no room for refused in words"
ui_expect_log 'Added swept flange along 3 edge(s)' "the swept flange added"
ui_expect_log 'TestDriver: done' "the flange made and edited through the panel"
ui_finish 'UI sheet swept flange'
