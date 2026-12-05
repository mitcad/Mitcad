#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MoveCommands.cpp app/framework/Command.hpp app/framework/Command.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/move-copy-other-component.mitcad-ui tools/ui-scripts/move-copy-other-component.json
# Move/Copy with Create Copy checked keeps Move Object at Bodies
# (mitcad#3424), through the real UI: the input script
# tools/ui-scripts/move-copy-other-component.mitcad-ui on the design
# mitcad-cli makes from tools/ui-scripts/move-copy-other-component.json.
# Create Copy checked before any pick, then a body of a placed component
# clicked: refused in words, Move Object stays Bodies; the root's own body
# copied (the original kept, one undo step); Create Copy toggled after a
# pick keeps Move Object and Objects; a body of another component taken
# while Create Copy was off makes the preview refuse once it is checked;
# with Create Copy off, the component's body still moves as its component.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-move-copy-other-component-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-move-copy-other-component.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/move-copy-other-component.json" --save "$work/move-copy-other-component.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design"; exit 1; }
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/move-copy-other-component.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/move-copy-other-component.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Move/Copy Create Copy driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'not taken: Create Copy copies only bodies of the active component' \
  "a body of another component refused in words while Create Copy is checked"
ui_expect_log 'Copied 1 bodies (' "the root's own body copied"
ui_expect_log 'Preview Move/Copy: not built: Create Copy copies only bodies of the active component' \
  "a body of another component taken before Create Copy refused by the preview"
ui_expect_log 'is of another component than the active one: moving O1 (Move Object: Components)' \
  "without Create Copy the component's body still moves as its component"
ui_expect_log 'TestDriver: done' "Move/Copy Create Copy keeps Bodies"
ui_finish 'UI Move/Copy Create Copy keeps Move Object at Bodies'
