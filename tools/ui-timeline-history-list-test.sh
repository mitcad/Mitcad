#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineWidget.hpp
# check-all sources: app/browser/TimelineHistoryList.cpp app/browser/TimelineHistoryList.hpp
# check-all sources: app/browser/MainWindowTimelineList.cpp app/browser/BrowserRows.hpp
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserPreferences.cpp app/browser/BrowserController.cpp
# check-all sources: app/browser/DocumentSnapshot.cpp app/view/ViewController.cpp app/MainWindowDocks.cpp
# check-all sources: app/framework/GlassCard.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: app/framework/FloatingLayout.cpp app/framework/FloatingLayout.hpp
# check-all sources: tools/ui-scripts/timeline-history-list.mitcad-ui
# check-all sources: tools/ui-scripts/timeline-history-list-docked.mitcad-ui
# check-all sources: tools/ui-scripts/timeline-history-list.json
# check-all sources: tools/ui-scripts/timeline-history-list-drag.mitcad-ui
# check-all sources: tools/ui-scripts/timeline-history-list-planes.json
# check-all sources: app/framework/TestDriverPointer.cpp app/projects/ProjectsPanel.cpp
# check-all sources: app/MainWindowJobs.cpp
# The timeline's History list (mitcad#2427, GitHub mitcad/Mitcad#581)
# through the real UI, the shared input scripts
# tools/ui-scripts/timeline-history-list.mitcad-ui (the Floating layout) and
# timeline-history-list-docked.mitcad-ui (the Docked layout:
# tools/ui-timeline-history-list-docked-test.sh, twice a day, mitcad#6063),
# also run by
# tools/ui-windows-timeline-history-list-test.ps1, on a design that
# mitcad-cli makes (tools/ui-scripts/timeline-history-list.json): Preferences
# › Display › Timeline: History list moves the timeline under the Browser,
# its rows name the items in timeline order with the group as a folder row;
# the marker dragged between two rows rolls the model back, and dragged
# a few pixels at a time it visits the boundaries in order while the
# Floating left column is held (mitcad#3799); the group's
# arrow folds it and opens it; a sketch's eye hides it (and a feature's its
# body); the context menu's Rename renames in the row; Strip brings the
# strip back. The marker's drags in the Floating layout
# (timeline-history-list-drag.mitcad-ui, mitcad#3842) on a design of
# offset planes in a project of many designs: through the planes with the
# Construction folder open, the controls with it folded and with the
# Projects card open and scrollable, a scrolling list's two edges, a drag
# released outside the list and one a modal dialog ends; the Docked run
# has the last two as its controls.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-timeline-history-list-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

# The layout this run checks: Floating, the default one. The Docked pass is
# a test of its own, tools/ui-timeline-history-list-docked-test.sh, which
# runs this script with docked, twice a day (mitcad#6063).
UI_LAYOUT_PASS=${UI_LAYOUT_PASS:-floating}
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-timeline-history-list.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/timeline-history-list.json" --save "$work/timeline-history-list.mitcad" || exit 1
# The marker drags' design (mitcad#3842, timeline-history-list-drag.mitcad-ui):
# in the project Planes, with 24 more designs, so that the Projects card's
# rows are more than it shows. (Floating only: the Docked run has no such
# drags.)
export MITCAD_PROJECTS_DIR=$work/projects
planes=$MITCAD_PROJECTS_DIR/Planes
mkdir -p "$planes"
[ "$UI_LAYOUT_PASS" = docked ] || (
  "$cli" run "$here/ui-scripts/timeline-history-list-planes.json" \
    --save "$planes/timeline-history-list-planes.mitcad" || exit 1
  for n in $(seq -w 1 24); do
    cp "$planes/timeline-history-list-planes.mitcad" "$planes/part-$n.mitcad" || exit 1
  done
  "$cli" project create "$planes" --author "UI Tester <tester@example.invalid>" || exit 1
) > "$work/setup.log" 2>&1 || { cat "$work/setup.log" >&2; ui_fail "the project Planes was not made"; exit 1; }
ui_start_display

# run_script <name> <layout> [design] [seconds]: one of the shared scripts,
# the app started on the design (the History list's own by default) in that
# layout, with the settings the runs share (each Floating run ends with the
# strip again for the next run), given 120 seconds unless told otherwise.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp "--chrome=$2" --open "${3:-$work/timeline-history-list.mitcad}"
  for _ in $(seq 1 $((${4:-120} * 5))); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "timeline history list driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the timeline history list ($1)"
}

if [ "$UI_LAYOUT_PASS" = docked ]; then
  run_script timeline-history-list-docked docked
  ui_finish 'UI Timeline history list, Docked'
  exit 0
fi
run_script timeline-history-list floating
# The marker drags with each set_marker job made 80 ms longer (mitcad#4934):
# longer than the first 50 ms wait, so that each step's job is waited for as
# a held drag's step is, without drawing ("Computing set_marker: waited for
# without drawing (a timeline marker drag's step)"), and no progress dialog
# ends the drag.
export MITCAD_TEST_JOB_SLEEP_MS=set_marker=80
run_script timeline-history-list-drag floating "$planes/timeline-history-list-planes.mitcad" 300
unset MITCAD_TEST_JOB_SLEEP_MS
ui_finish 'UI Timeline history list'
