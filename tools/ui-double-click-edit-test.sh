#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowFlexEdit.cpp app/MainWindowContextMenu.cpp app/MainWindow.cpp app/MainWindow.hpp
# check-all sources: app/OcctViewer.cpp app/framework/Selection.cpp app/framework/TestDriver.cpp
# check-all sources: app/framework/CardSecondPress.cpp app/framework/CardSecondPress.hpp
# check-all sources: tools/ui-scripts/double-click-edit.mitcad-ui tools/ui-scripts/double-click-edit.json tools/cli
# A double-click in the 3D view edits the feature that made the item
# (mitcad#4143) through the real UI, the shared input script
# tools/ui-scripts/double-click-edit.mitcad-ui (also run by
# tools/ui-windows-double-click-edit-test.ps1) on a design that mitcad-cli
# makes (tools/ui-scripts/double-click-edit.json): a box extruded from a
# sketch with a fillet on one edge and a Flex item beside it. A single
# click on the box's top face only selects it; a double-click there opens
# Extrude's edit panel, one on the fillet's face Fillet's, and Esc closes
# each with the model unchanged; a double-click on the Flex item still
# opens its own edit session. Shift+double-click opens the sketch of the
# feature that made a face (mitcad#5089): Sketch1 from the top face, a
# menu of the sweep's two sketches, nothing from the fillet's face; the
# context menu offers Edit Sketch on them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-double-click-edit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-double-click-edit.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/double-click-edit.mitcad-ui
"$cli" run "$here/ui-scripts/double-click-edit.json" --save "$work/double-click-edit.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/double-click-edit.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'double-click edit driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Double-click on an item of F2 opens Edit Extrude1' 'a double-click on the top face opened Extrude'
ui_expect_log 'Editing F2 with Extrude' 'Extrude'"'"'s edit panel opened'
ui_expect_log 'Double-click on an item of F3 opens Edit Fillet1' 'a double-click on the fillet'"'"'s face opened Fillet'
ui_expect_log 'Editing F3 with Fillet' 'Fillet'"'"'s edit panel opened'
ui_expect_log 'Flex: double-click on F4 opens its edit session' 'the Flex item opened its own session'
ui_expect_log 'Shift+double-click on an item of F2 opens sketch F1' 'Shift+double-click on the top face opened Sketch1'
ui_expect_log 'Editing sketch F1 (Sketch1)' 'Sketch1 opened in sketch mode'
ui_expect_log 'Shift+double-click on an item of F3: no sketch to open' 'Shift+double-click on the fillet'"'"'s face opened nothing'
ui_expect_log 'Shift+double-click on an item of F7 opens sketch F6' 'the sweep'"'"'s sketch chosen from its menu opened'
ui_expect_log 'Context menu Edit Sketch: Sketch2 | Sketch3' 'the context menu listed the sweep'"'"'s sketches'
ui_expect_log 'TestDriver: done' 'a double-click in the view edits the feature'
# Exactly one edit of each (anchored: the driver echoes its own script lines).
for uid in F2 F3; do
  opened=$(grep -c "^Double-click on an item of $uid opens " "$UI_LOG")
  [ "$opened" -eq 1 ] || ui_fail "the edit of $uid opened $opened times, expected 1"
done
echo "ok   each edit opened once, the single click opened none"
ui_finish 'UI double-click edits the feature'
