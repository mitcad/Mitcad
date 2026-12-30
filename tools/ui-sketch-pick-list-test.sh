#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchPickList.cpp app/sketch/SketchPickListView.cpp app/sketch/SketchController.cpp
# check-all sources: app/sketch/SketchItemList.cpp app/view/PickList.cpp app/view/PickListView.cpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-pick-list.mitcad-ui tools/ui-scripts/sketch-pick-list.json
# The pick list of sketch editing (mitcad#2957, GitHub mitcad/Mitcad#966)
# through the real UI, the shared input script
# tools/ui-scripts/sketch-pick-list.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/sketch-pick-list.json), in the Floating layout and
# in the Docked one: a press held still where a
# construction line runs along a projected line lists both in words, either
# row selects its curve alone, Ctrl adds one, an ordinary line over a
# construction line lists both, Esc closes the list; a short click, a drag
# of a single curve held still first and a drawing tool's press stay as
# they were.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-pick-list-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-pick-list.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$work/workflow.mitcad-ui
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch2 at '/" \
  "$here/ui-scripts/sketch-pick-list.mitcad-ui" > "$MITCAD_TEST_INPUT"
"$cli" run "$here/ui-scripts/sketch-pick-list.json" --save "$work/sketch-pick-list.mitcad" || exit 1
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  export MITCAD_TEST_WORK=$work/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$work/sketch-pick-list.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch pick list driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$layout: overlapping sketch curves listed and each picked alone; clicks, drags and tools as before"
done
ui_finish 'UI sketch pick list'
