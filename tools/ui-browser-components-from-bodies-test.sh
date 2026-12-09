#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/framework/HybridAssembly.cpp
# check-all sources: app/framework/MoveToComponentDialog.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/document/components.rs core/model/src/document/move_destination.rs tools/cli
# check-all sources: tools/ui-scripts/browser-components-from-bodies.json
# check-all sources: tools/ui-scripts/browser-components-from-bodies.mitcad-ui
# The Browser's Create Components from Bodies and Move to Component… on
# several selected body rows (mitcad#3824, GitHub mitcad/Mitcad#1326)
# through the real UI (tools/ui-scripts/browser-components-from-bodies.mitcad-ui)
# on a design mitcad-cli makes (tools/ui-scripts/browser-components-from-bodies.json):
#   - Four of a component's five bodies selected: Create Components from
#     Bodies makes a component for each of the four in one undo step
#     (Undo, Redo), the fifth stays.
#   - The same four: Move to Component… lists them, Create New puts them
#     into one new component in one undo step.
#   - Two of the root's three bodies: the hybrid assembly question for
#     both; Cancel changes nothing, Move with Their Features and Continue
#     as Is each make both components.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-browser-components-from-bodies-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-browser-components-from-bodies.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
design=$work/browser-components-from-bodies.mitcad
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_STEP_MS=100
"$cli" run "$here/ui-scripts/browser-components-from-bodies.json" --save "$design" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli'
}
ui_start_display
export MITCAD_TEST_INPUT=$here/ui-scripts/browser-components-from-bodies.mitcad-ui
ui_start_app --ui=qt --no-mcp --no-recovery --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'browser components from bodies: driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the Browser commands on selected bodies'
ui_expect_log 'Components from ' 'Create Components from Bodies on the selection'
ui_expect_log 'Move to Component on 4 selected bodies' 'Move to Component on the selection'
ui_finish 'UI Browser component commands on selected bodies'
