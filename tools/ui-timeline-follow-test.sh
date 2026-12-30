#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineWidget.hpp
# check-all sources: app/browser/TimelineHistoryList.cpp app/browser/TimelineHistoryList.hpp
# check-all sources: app/browser/BrowserController.cpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/timeline-follow.mitcad-ui
# The timeline follows the marker (mitcad#4538, GitHub mitcad/Mitcad#1550)
# through the real UI, the input script tools/ui-scripts/timeline-follow
# .mitcad-ui, in the Floating and the Docked layout, on a design longer than
# the window that mitcad-cli makes here (a box, Base, then 40 empty
# sketches Step1 to Step40): a feature added at the marker, Undo, Redo and
# the playback buttons bring the marker and the newest feature into view,
# in the strip and in the History list; an older feature edited while the
# view looks back leaves the view where it is.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-timeline-follow-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-timeline-follow.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
{
  printf '[\n  {"cmd": "add_feature", "name": "Base", "def": {"type": "box", "plane": "xy", "corner": [0, 0],'
  printf ' "length": 40, "width": 40, "height": 5, "operation": "new_body"}}'
  for n in $(seq 1 40); do
    printf ',\n  {"cmd": "sketch.create", "name": "Step%d"}' "$n"
  done
  printf '\n]\n'
} > "$work/timeline-follow.json"
"$cli" run "$work/timeline-follow.json" --save "$work/timeline-follow.mitcad" || exit 1
ui_start_display

# run_script <layout>: the shared script on the design in that layout (each
# run ends with the strip again for the next one).
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/timeline-follow.mitcad-ui
  ui_start_app --ui=qt --no-mcp "--chrome=$1" --open "$work/timeline-follow.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "timeline follow driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the timeline follows the marker ($1)"
}

run_script floating
if ui_layout_part docked; then
  run_script docked
fi
ui_finish 'UI Timeline follow'
