#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSearch.cpp app/framework/CommandSearch.hpp
# check-all sources: app/framework/CommandSearchRank.cpp app/framework/CommandSearchRank.hpp
# check-all sources: app/framework/RecentCommandGrid.cpp app/framework/RecentCommandGrid.hpp
# check-all sources: app/framework/CommandRegistry.cpp app/framework/CommandRegistry.hpp app/framework/Command.hpp
# check-all sources: app/MainWindow.cpp app/framework/TestDriver.cpp app/framework/TestDriverCommands.cpp
# check-all sources: tools/ui-scripts/recent-commands-sketch.mitcad-ui tools/ui-scripts/recent-commands-sketch.json
# check-all sources: tools/cli
# Recent Commands in a sketch (mitcad#4127) through the real UI, the shared
# input script tools/ui-scripts/recent-commands-sketch.mitcad-ui on a design
# that mitcad-cli makes (tools/ui-scripts/recent-commands-sketch.json): in a
# 2D sketch Ctrl+R opens Recent Commands with the sketch's own list, R still
# starts 2-Point Rectangle; after 2-Point Rectangle and Center Diameter
# Circle the Recent grid lists them, the newest first, and an icon or a
# typed row starts its tool; the view's context menu offers Recent Commands
# there; after the sketch R and Ctrl+R open the model's list without the
# sketch's starts; in a 3D sketch its own tools head the list and an icon
# starts one, and R opens nothing.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-recent-commands-sketch-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-recent-commands-sketch.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/recent-commands-sketch.mitcad-ui
"$cli" run "$here/ui-scripts/recent-commands-sketch.json" --save "$work/recent-commands-sketch.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/recent-commands-sketch.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'recent commands in a sketch driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Recent commands list: sketch' 'Recent Commands showed the sketch list in a sketch'
ui_expect_log 'Command search chose sketch.rectangle' 'an icon of the sketch list started 2-Point Rectangle'
ui_expect_log 'Command search chose sketch.circle' 'Enter on a typed row started Center Diameter Circle'
ui_expect_log 'Command search chose sketch.point' 'an icon of the sketch list started Point in a 3D sketch'
ui_expect_log 'TestDriver: done' 'the sketch list, the keys, the context menu and the 3D sketch as expected'
ui_finish 'UI Recent Commands in a sketch'
