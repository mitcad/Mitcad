#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/MenuBarReveal.cpp app/framework/MenuBarReveal.hpp app/framework/TitleBar.cpp
# check-all sources: app/drawings/DrawingSheetView.cpp app/drawings/DrawingWorkspace.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp
# check-all sources: tools/ui-scripts/drawing-alt-drag-menu.mitcad-ui tools/ui-scripts/drawing-section-drag.json tools/cli
# Alt during a drawing sheet's tool or drag opens no menu (mitcad#4184, the
# drawing sheet's part of mitcad#4101, GitHub mitcad/Mitcad#1407): Alt held
# and released while Section View's line and then its view follow the
# pointer with no button held, and while a section's corner is dragged
# (Alt pressed during the drag, held through the release), logs no "Menus
# by the keys"; the click and the drop with Alt held are placed where they
# are, without snapping; Alt alone afterwards still opens the ☰ menu. The
# steps are tools/ui-scripts/drawing-alt-drag-menu.mitcad-ui on a plate with
# holes and its drawing that mitcad-cli makes
# (tools/ui-scripts/drawing-section-drag.json), in the Docked and the
# Floating layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-alt-drag-menu-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-alt-drag-menu.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-alt-drag-menu.mitcad-ui
ui_start_display

# alt_drags NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design in a folder of its own.
alt_drags() {
  local name=$1
  shift
  echo "=== Alt during drawing sheet drags, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/drawing-section-drag.json" --save "$files/plate.mitcad" > "$files/cli.log" 2>&1 ||
    { cat "$files/cli.log"; ui_fail "$name: mitcad-cli: the design"; }
  ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs "$@" --open "$files/plate.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Alt drag menu driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawing point 1 at 150.0,130.0 (snapped)' "$name: Section View's first click snapped"
  ui_expect_log 'Drawing placing view' "$name: the second click with Alt held ended the line"
  ui_expect_log 'Drawing view 2 section line corner 1 dragged to ' "$name: the corner dragged with Alt held"
  ui_expect_log 'Menus by the keys (Alt)' "$name: Alt alone after the drags still opens the ☰ menu"
  ui_expect_log 'TestDriver: quit' "$name: Alt during a sheet tool or a sheet drag opens no menu"
}

if ui_layout_part docked; then
  alt_drags "Docked" --chrome=docked
fi
alt_drags "Floating" --chrome=floating
ui_finish 'UI Alt during a drawing sheet drag'
