#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowFullScreen.cpp app/framework/CommandRegistry.cpp
# check-all sources: app/framework/CommandRegistry.hpp app/framework/Command.hpp
# check-all sources: app/resources/layout/default.json app/framework/TestDriverDocumentWindows.cpp
# check-all sources: tools/ui-scripts/full-screen.mitcad-ui tools/ui-scripts/full-screen-custom-key.mitcad-ui
# View › Full Screen (mitcad#3100, GitHub mitcad/Mitcad#937) through the real
# UI, in the Floating and the Docked layout, each with two starts of MitCad
# running the shared input scripts (also run by
# tools/ui-windows-full-screen-test.ps1):
#   1. tools/ui-scripts/full-screen.mitcad-ui, a fresh profile: F11 and
#      View › Full Screen enter and leave full screen from a normal window
#      (back at its place and size) and from a maximized one (maximized
#      again); the check mark follows a full screen set on the window
#      itself; a command's panel stays usable through the change; in full
#      screen the workspace list, Command Search, the Create drop-down, a
#      sketch palette's drop-down and the menu button's menu open and work
#      (mitcad#4097, GitHub mitcad/Mitcad#1394).
#   2. tools/ui-scripts/full-screen-custom-key.mitcad-ui, F11 saved as
#      Toolbar Panel's own key: it stays the user's, nothing clashes, and
#      View › Full Screen works without a key.
#
# Runs headless on Xvfb (see ui-test-lib.sh). MitCad is started here, not with
# ui_start_app, which moves the window to the screen's corner once it shows.
# Usage: tools/ui-full-screen-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
CONF=$UI_CONFIG/Mitcad/Mitcad.conf

# run layout script name: one start of MitCad in the layout, running
# tools/ui-scripts/full-screen<script>.mitcad-ui; the app ends with it.
run() {
  local layout=$1 name=$3
  echo "--- $name"
  export MITCAD_TEST_INPUT=$here/ui-scripts/full-screen$2.mitcad-ui
  "$UI_APP" --no-recovery --ui=qt --no-mcp "--chrome=$layout" > "$UI_LOG" 2>&1 &
  UI_RUNNER=$!
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$name: the full screen driver timed out"
  wait "$UI_RUNNER" ||
    ui_fail "$name: the full screen driver failed: $(grep -E 'TestDriver|Full screen' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name"
  grep -E '^Full screen ' "$UI_LOG" | sed 's/^/     /'
}

ui_start_display
mkdir -p "$(dirname "$CONF")"
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  : > "$CONF"
  run "$layout" "" "$layout: F11 and View › Full Screen from a normal and a maximized window"
  printf '[shortcuts]\nview.toolbar_panel=F11\n' > "$CONF"
  run "$layout" "-custom-key" "$layout: F11 kept as the user's Toolbar Panel key"
done

ui_finish 'UI full screen test'
