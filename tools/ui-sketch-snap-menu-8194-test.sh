#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowSketchSnapMenu.cpp app/drawings/DraftSnapMenu.cpp app/framework/Dialogs.cpp app/framework/TestDriver.cpp
# check-all sources: app/sketch/SketchSnapChoices.cpp app/sketch/Sketch3dSnapChoices.cpp app/sketch/SnapChoices.hpp app/sketch/SketchSnap.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/DrawTools.cpp app/sketch/Sketch3dTools.cpp app/sketch/Sketch3dSnaps.cpp
# check-all sources: app/sketch/SketchBlocks.cpp app/sketch/SketchSymbols.cpp
# check-all sources: tools/ui-scripts/sketch-snap-menu-8194.mitcad-ui tools/ui-scripts/sketch-snap-menu-8194.json tools/cli
# The Object snap menu at a sketch's point prompts (mitcad#8194) through the
# real UI, the input script tools/ui-scripts/sketch-snap-menu-8194.mitcad-ui on
# the design that mitcad-cli makes (tools/ui-scripts/sketch-snap-menu-8194.json):
# Midpoint unchecked and checked again while a Line is drawn, each action for
# the next point, Esc, a plain right click, Shift + right-drag in a navigation
# that pans with it, another edit of the sketch, the actions for a Text, a block
# and a symbol's base point, and a 3D sketch's prompts.
# Which candidates a check leaves out is app.unit's objectSnapChoiceTests and
# snapTests (3D).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-snap-menu-8194-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-snap-menu-8194.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/sketch-snap-menu-8194.json" --save "$work/snaps.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
# The script waits for what each step shows, never for a time, and reads no
# pixels of the view.
export MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
export MITCAD_VIEWPORT_SCALE=0.5
mkdir -p "$UI_CONFIG/Mitcad"
printf '\n[view]\nanimate=false\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-snap-menu-8194.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/snaps.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch object snap menu driver timed out'; exit 1; }
wait "$UI_RUNNER" || { grep -n "TestDriver\|bject snap\|ketch snap\|Added line\|3D sketch command" "$UI_LOG" | tail -60 >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'the checks and the actions gave the points of the 2D and the 3D sketch'
ui_finish 'UI object snap menu in sketches'
