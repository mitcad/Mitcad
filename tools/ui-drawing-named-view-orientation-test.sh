#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverWidgets.cpp tools/cli
# check-all sources: app/framework/TestDriverModel.cpp core/model/src/document/views.rs
# check-all sources: core/model/src/drawing/def.rs core/model-api/src/drawings.rs core/model-api/src/drawing.rs
# check-all sources: tools/ui-scripts/drawing-named-view-orientation.mitcad-ui
# check-all sources: tools/ui-scripts/drawing-named-view-orientation.json
# A base view's Orientation along the design's named views (mitcad#4361)
# through the real UI, the input script
# tools/ui-scripts/drawing-named-view-orientation.mitcad-ui on a design
# that mitcad-cli makes (tools/ui-scripts/drawing-named-view-orientation.json:
# a block with two named views, its front view and the view projected from
# it), run in the Docked layout and again in the Floating one: Base View's
# Orientation lists the named views after Current View and places a view
# along one of them; the front view's Orientation set to the other turns it
# in one undo step, and Undo puts it back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-named-view-orientation-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-named-view-orientation.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-named-view-orientation.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-named-view-orientation.json" --save "$work/block.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }
echo "ok   a block with two named views, its front view and a view projected from it"
ui_start_display

# run <layout name> [app arguments...]: the input script once in a layout.
run() {
  local layout=$1
  shift
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "$@" --open "$work/block.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "named view orientation driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log '"cmd":"add_drawing_view"' "a base view placed along a named view ($layout)"
  ui_expect_log 'TestDriver: done' \
    "named views listed in Orientation, placed along one and a view turned to another, undone ($layout)"
  UI_RUNNER=""
}

if ui_layout_part docked; then
  run Docked
fi
run Floating --chrome=floating
ui_finish 'UI drawing named view orientation'
