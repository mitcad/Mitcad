#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineWidget.hpp
# check-all sources: app/browser/TimelineHistoryList.cpp app/browser/TimelineHistoryList.hpp
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserController.hpp
# check-all sources: app/framework/DocumentSession.cpp app/framework/Diagnostics.hpp
# check-all sources: tools/ui-scripts/timeline-follow-slow.mitcad-ui tools/cli
# The timeline follows a marker whose move takes long (mitcad#6609): the
# playback buttons with each set_marker job made 500 ms longer
# (MITCAD_TEST_JOB_SLEEP_MS), in the strip and in the History list, through
# the real UI, the input script tools/ui-scripts/timeline-follow-slow
# .mitcad-ui, on a design longer than the window that mitcad-cli makes here
# (a box, Base, then 80 empty sketches Step1 to Step80). A press that moves
# nothing leaves nothing behind that a later change follows. One layout: the
# follow is the same code in the Docked one, which
# tools/ui-timeline-follow-test.sh runs.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-timeline-follow-slow-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-timeline-follow-slow.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
{
  printf '[\n  {"cmd": "add_feature", "name": "Base", "def": {"type": "box", "plane": "xy", "corner": [0, 0],'
  printf ' "length": 40, "width": 40, "height": 5, "operation": "new_body"}}'
  for n in $(seq 1 80); do
    printf ',\n  {"cmd": "sketch.create", "name": "Step%d"}' "$n"
  done
  printf '\n]\n'
} > "$work/timeline-follow-slow.json"
"$cli" run "$work/timeline-follow-slow.json" --save "$work/timeline-follow-slow.mitcad" || exit 1
ui_start_display

export MITCAD_TEST_JOB_SLEEP_MS=set_marker=500
export MITCAD_TEST_INPUT=$here/ui-scripts/timeline-follow-slow.mitcad-ui
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/timeline-follow-slow.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "timeline follow driver timed out (slow moves)"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the timeline follows a marker whose move takes long"
ui_finish 'UI Timeline follow, slow moves'
