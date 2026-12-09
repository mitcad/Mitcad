#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSearch.cpp app/framework/CommandSearch.hpp
# check-all sources: app/framework/CommandSearchRank.cpp app/framework/CommandSearchRank.hpp
# check-all sources: app/framework/RecentCommandGrid.cpp app/framework/RecentCommandGrid.hpp
# check-all sources: app/framework/CommandIconGrid.cpp app/framework/CommandIconGrid.hpp
# check-all sources: app/MainWindow.cpp app/framework/TestDriver.cpp app/framework/TestDriverCommands.cpp
# check-all sources: tools/ui-scripts/recent-commands.mitcad-ui tools/ui-scripts/recent-commands.json tools/cli
# Recent Commands (R, mitcad#3492) through the real UI, the shared input
# script tools/ui-scripts/recent-commands.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/recent-commands.json): with nothing
# recorded R says so; after Extrude, Fillet and Extrude again R lists
# Extrude, then Fillet; "fil" keeps Fillet at the top and Enter starts it;
# Esc closes the list; in Extrude's Distance field R types the letter; in a
# sketch R starts 2-Point Rectangle, and the sketch's starts are not
# recorded. The Pinned and Recent grids (mitcad#3803): a typed result and
# a recent icon pinned without running them, a pin moved with Ctrl+Right
# and run by a click, Tab, the arrows and Enter in the Pinned grid, pins
# unpinned from an icon and a typed row, Most used and Newest first.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-recent-commands-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-recent-commands.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/recent-commands.mitcad-ui
"$cli" run "$here/ui-scripts/recent-commands.json" --save "$work/recent-commands.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/recent-commands.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'recent commands driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Recent commands opened' 'R opened Recent Commands'
ui_expect_log 'Command search chose solid.fillet' 'Enter started Fillet from the list'
ui_expect_log 'Sketch tool 2-Point Rectangle' 'R in a sketch started 2-Point Rectangle'
ui_expect_log 'Recent commands pinned solid.chamfer' 'a typed result pinned from its row'
ui_expect_log 'Command search chose solid.chamfer' 'Enter in the Pinned grid started Chamfer'
ui_expect_log 'TestDriver: done' 'order, typed matches, Esc, the value field and the sketch as expected'
ui_finish 'UI Recent Commands'
