#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSearch.cpp app/framework/CommandSearch.hpp
# check-all sources: app/framework/CommandIconGrid.cpp app/framework/CommandIconGrid.hpp
# check-all sources: app/framework/RecentCommandGrid.cpp app/framework/RecentCommandGrid.hpp
# check-all sources: app/framework/WindowStyle.cpp app/framework/WindowStyle.hpp
# check-all sources: app/framework/TestDriverWidgets.cpp
# check-all sources: tools/ui-scripts/recent-commands-layout.mitcad-ui tools/ui-scripts/recent-commands.json
# check-all sources: tools/cli
# Recent Commands' layout and size (R, mitcad#4104, GitHub mitcad/Mitcad#1413)
# through the real UI, the input script
# tools/ui-scripts/recent-commands-layout.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/recent-commands.json), with one pinned
# command and ten recent ones in the test's settings, in the Floating and
# the Docked layout: the header as a panel's title row, both grids and the
# list under the field shown; the window exactly as high as its sections and
# no heading taller than its text when R opens, after a text typed and
# cleared, with Keep visible on and off; Close closes it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-recent-commands-layout-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-recent-commands-layout.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/recent-commands-layout.mitcad-ui
ui_start_display

# layout NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design in a folder of its own, with the pin and the ten
# recent commands written into the settings first (the newest first).
layout() {
  local name=$1
  shift
  echo "=== Recent Commands layout, $name"
  local files=$work/$name
  mkdir -p "$files" "$UI_CONFIG/Mitcad"
  export MITCAD_TEST_WORK=$files
  printf '[General]\nrecentCommandPins=solid.chamfer\nrecentCommands=%s\n' \
    'solid.extrude, solid.fillet, solid.revolve, solid.hole, sketch.create, view.fit, view.home, solid.parameters, solid.material, view.look_at' \
    > "$UI_CONFIG/Mitcad/Mitcad.conf"
  "$cli" run "$here/ui-scripts/recent-commands.json" --save "$files/recent-commands.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/recent-commands.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Recent Commands driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Recent commands opened' "$name: R opened Recent Commands"
  ui_expect_log 'Recent commands keep visible: on' "$name: Keep visible turned on"
  ui_expect_log 'Recent commands keep visible: off' "$name: Keep visible turned off"
  ui_expect_log 'Recent commands closed by its Close button' "$name: Close closed it"
  ui_expect_log 'TestDriver: done' "$name: the size and the sections as expected"
}

layout "Floating" --chrome=floating
if ui_layout_part docked; then
  layout "Docked" --chrome=docked
fi
ui_finish 'UI Recent Commands layout'
