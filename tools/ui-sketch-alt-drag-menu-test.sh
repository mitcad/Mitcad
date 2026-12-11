#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/MenuBarReveal.cpp app/framework/MenuBarReveal.hpp app/framework/TitleBar.cpp
# check-all sources: app/sketch/SketchController.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp
# check-all sources: tools/ui-scripts/sketch-alt-drag-menu.mitcad-ui tools/ui-scripts/sketch-alt-drag-menu.json tools/cli
# Alt during a sketch drag opens no menu (mitcad#4101, GitHub
# mitcad/Mitcad#1407): Alt held and released while Printable Circle places
# its Diameter, and while a point is dragged (Alt held through the release,
# and Alt released with the button still held), logs no "Menus by the
# keys"; the point dragged with Alt is placed where it is dropped, without
# snapping; Alt alone afterwards still opens the ☰ menu. The steps are
# tools/ui-scripts/sketch-alt-drag-menu.mitcad-ui on a sketch that
# mitcad-cli makes (tools/ui-scripts/sketch-alt-drag-menu.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-alt-drag-menu-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-alt-drag-menu.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$work/workflow.mitcad-ui
sed -e "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-alt-drag-menu.mitcad-ui" > "$MITCAD_TEST_INPUT"
"$cli" run "$here/ui-scripts/sketch-alt-drag-menu.json" --save "$work/alt.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/alt.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'alt drag menu driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'off (Shift or Alt)' 'Alt held through the drop turns the drag snap off'
ui_expect_log 'Menus by the keys (Alt)' 'Alt alone after the drags still opens the ☰ menu'
ui_expect_log 'TestDriver: done' 'Alt during a sketch tool placement or a point drag opens no menu'
ui_finish 'UI Alt during a sketch drag'
