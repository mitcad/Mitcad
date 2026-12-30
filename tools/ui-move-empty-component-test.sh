#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MoveCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: app/browser/BrowserController.cpp
# check-all sources: core/model/src/features/moves.rs core/model/src/features/occurrence.rs tools/cli
# check-all sources: tools/ui-scripts/move-empty-component.mitcad-ui
# check-all sources: tools/ui-scripts/move-empty-component.json
# check-all sources: tools/ui-scripts/move-empty-component-check.json
# Move/Copy and Pose Component of components without geometry (mitcad#7371,
# GitHub mitcad/Mitcad#2039), the input script
# tools/ui-scripts/move-empty-component.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/move-empty-component.json: empty
# components in a turned one, no body and no curve): the Browser row offers
# the move, its handles sit at the empty component's origin, it is edited,
# undone and redone, two empty components turn together, a filled one
# beside an empty one gives the middle, and the saved design has the
# geometry made afterwards in the moved places
# (tools/ui-scripts/move-empty-component-check.json). The reported design:
# tools/ui-move-empty-component-reported-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-move-empty-component-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-move-empty-component.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/move-empty-component.mitcad-ui
"$CLI" run "$here/ui-scripts/move-empty-component.json" --save "$WORK/design.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail 'the design could not be made'; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/design.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Move/Copy of empty components driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'every step passed'
"$CLI" run "$here/ui-scripts/move-empty-component-check.json" --open "$WORK/design.mitcad" ||
  ui_fail 'the saved design does not have the components where they were moved'
ui_finish 'UI Move/Copy of empty components'
