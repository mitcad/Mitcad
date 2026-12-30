#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSearch.cpp app/framework/CommandSearch.hpp
# check-all sources: app/framework/CommandSearchPlace.cpp app/framework/CommandSearchPlace.hpp
# check-all sources: app/MainWindow.cpp app/framework/TestDriverCommands.cpp app/framework/TestDriverWidgets.cpp
# check-all sources: tools/ui-scripts/recent-commands-keep-visible.mitcad-ui tools/ui-scripts/recent-commands.json
# check-all sources: tools/cli
# Recent Commands' Keep visible and its place (R, mitcad#3849) through the
# real UI, the input script tools/ui-scripts/recent-commands-keep-visible.mitcad-ui
# on a design that mitcad-cli makes (tools/ui-scripts/recent-commands.json),
# in the Floating and the Docked layout: off (the default), a command run
# from R closes it; on, commands run from it start in the design while it
# stays open, through a click in the design, S and Esc; moved by its handle
# it stays where it was dropped, fitted back onto the screen when dropped
# past its edge, and opens there again; off again, it closes as before.
# The second display's cases (another size and work area, disconnected) are
# the unit test command_search_place's: Xvfb has one screen.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-recent-commands-keep-visible-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-recent-commands-keep-visible.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/recent-commands-keep-visible.mitcad-ui
ui_start_display

# keep_visible NAME [app arguments]: the script's steps in one layout, on a
# new copy of the design in a folder of its own.
keep_visible() {
  local name=$1
  shift
  echo "=== Recent Commands Keep visible, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/recent-commands.json" --save "$files/recent-commands.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/recent-commands.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Recent Commands driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Recent commands keep visible: on' "$name: Keep visible turned on"
  ui_expect_log 'Recent commands stay visible' "$name: a command run from the kept list left it open"
  ui_expect_log 'Recent commands moved by its handle to' "$name: moved by its handle"
  ui_expect_log 'Recent commands keep visible: off' "$name: Keep visible turned off"
  ui_expect_log 'TestDriver: done' "$name: Keep visible and the place as expected"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  keep_visible "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  keep_visible "Docked" --chrome=docked
fi
ui_finish 'UI Recent Commands Keep visible'
