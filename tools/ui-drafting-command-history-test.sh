#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/command core/drafting/src/variables.rs core/drafting/src/matching.rs
# check-all sources: tools/ui-scripts/drafting-command-history.mitcad-ui tools/ui-scripts/drafting-command-history.json
# check-all sources: tools/ui-scripts/drafting-command-history-floating.mitcad-ui
# The drafting command line's input history, U typed, a variable typed and
# Match Properties (mitcad#5228) through the real UI, the shared input
# script tools/ui-scripts/drafting-command-history.mitcad-ui (also run by
# tools/ui-windows-drafting-command-history-test.ps1 and
# tools/ui-macos-drafting-command-history-test.sh) on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-command-history.json):
# LTSCALE typed and changed, a circle drawn, Up recalling C, U undoing the
# circle through the window's Undo, MA copying a line's layer onto another;
# the command history shown by its button and by F2 and copied
# (mitcad#5239). Then the history alone in the Floating layout, in a second
# run (tools/ui-scripts/drafting-command-history-floating.mitcad-ui): its
# place there is the strip's own edge.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-command-history-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-command-history.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-command-history.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-command-history.mitcad-ui
ui_start_display
# The driver's run to its end.
driver_done() {
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting command history driver timed out'; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
driver_done
ui_expect_log '"undo":"Variable in the paper space of Sheet1 of Drawing1"' 'LTSCALE typed was one undo step'
ui_expect_log 'Drafting input recalled: c' 'Up recalled C'
ui_expect_log 'Undo: Circle in the paper space of Sheet1 of Drawing1' "U undid the circle through the window's Undo"
ui_expect_log 'TestDriver: model text entity.layer = 8' 'MA copied the layer (Walls, by its handle)'
ui_expect_log 'Drafting command history opened by button: ' "the button opened the command history"
ui_expect_log 'Drafting command history closed by F2' 'F2 closed the command history'
ui_expect_log 'TestDriver: done' 'the command line took the variable, the circle, Up, U and MA, and showed its history'
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-command-history-floating.mitcad-ui
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/drafting.mitcad"
driver_done
ui_expect_log 'Drafting command history closed by close button' 'the Floating layout showed the command history'
ui_expect_log 'TestDriver: done' 'the command history was shown and copied in the Floating layout'
ui_finish 'UI drafting command history'
