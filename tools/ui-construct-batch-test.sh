#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ConstructCommands.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandSessionPicks.cpp app/MainWindow.cpp
# check-all sources: core/model/src/features/construction tools/cli
# check-all sources: tools/ui-scripts/construct-batch.mitcad-ui tools/ui-scripts/construct-batch.json
# Construction features in batches (mitcad#2670, GitHub mitcad/Mitcad#726)
# through the real UI, the input script tools/ui-scripts/construct-batch.
# mitcad-ui on a design that mitcad-cli makes (tools/ui-scripts/construct-
# batch.json, two separate cylinders): Axis Through Cylinder/Cone/Torus on
# two faces adds an axis through each as one undo step, one face still
# adds one axis and its edit keeps one face; Shift + click on Axis Through
# Two Planes' OK adds the axis and opens the command again with its picks
# empty, a plain click, Enter and a secondary click do not. Offset Plane
# (for the one-pick construction commands, its Distance kept), Point Offset
# from Plane or Face (its Offset kept) and Coordinate System do the same
# (mitcad#5784), and Cancel in the run they opened keeps what was added; an
# edit offers no Shift-click, and Points from Coordinates keeps OK's plain
# tooltip. In the Floating layout (Docked in this test's twin).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-construct-batch-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-construct-batch.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/construct-batch.mitcad-ui
"$cli" run "$here/ui-scripts/construct-batch.json" --save "$work/construct-batch.mitcad" || exit 1
ui_start_display

# run <layout> [app arguments...]: the input script in one layout.
run() {
  local layout=$1
  shift
  cp "$work/construct-batch.mitcad" "$work/construct-batch-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/construct-batch-$layout.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "construct batch driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Axis Through Cylinder/Cone/Torus: 2 features added as one undo step' \
    "two round faces gave two axes in one undo step ($layout)"
  ui_expect_log 'Axis Through Two Planes again (Shift+click on OK)' \
    "Shift + click on OK opened Axis Through Two Planes again ($layout)"
  ui_expect_log 'Offset Plane again (Shift+click on OK)' \
    "Shift + click on OK opened Offset Plane again ($layout)"
  ui_expect_log 'Coordinate System again (Shift+click on OK)' \
    "Shift + click on OK opened Coordinate System again ($layout)"
  ui_expect_log 'TestDriver: done' "the construction batches ($layout)"
}

if ui_layout_part docked; then
  run docked
fi
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  run floating --chrome=floating
fi
ui_finish 'UI construction batches'
