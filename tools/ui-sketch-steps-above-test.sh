#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/MainWindowSketchSteps.cpp app/browser/TimelineWidget.cpp
# check-all sources: app/browser/TimelineWidget.hpp app/browser/TimelineHistoryList.cpp
# check-all sources: app/browser/TimelineHistoryList.hpp app/browser/BrowserPreferences.cpp
# check-all sources: app/browser/BrowserPreferences.hpp app/browser/MainWindowTimelineList.cpp
# check-all sources: app/browser/MainWindowTimelinePanel.cpp app/MainWindow.cpp app/MainWindow.hpp
# check-all sources: app/sketch/SketchItemList.cpp app/sketch/SketchItemList.hpp
# check-all sources: app/view/ViewController.cpp app/view/PreferencesRestore.cpp
# check-all sources: tools/ui-scripts/sketch-steps-above.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-steps-above-docked.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-steps-above.json tools/cli
# A sketch's work steps above the timeline (mitcad#5214, GitHub
# mitcad/Mitcad#1705) through the real UI, in the Floating and the Docked
# layout, on a design mitcad-cli makes (tools/ui-scripts/sketch-steps-above.json):
# tools/ui-scripts/sketch-steps-above.mitcad-ui (Floating) checks the
# default (the steps in the timeline's place), then Preferences › Display ›
# Sketch steps: Above the timeline: while Sketch1 is edited the timeline
# stays, its cell marked and read-only, the steps over the view above the
# strip (the view's height unchanged), at the top of the timeline's place in
# the Timeline's own window and for the History list; outside sketch mode a
# card of the sketch's steps above its cell or row while the pointer rests
# on it or while it is the one selected, read-only, gone afterwards; and the
# default again. tools/ui-scripts/sketch-steps-above-docked.mitcad-ui does
# the same in the Docked layout (the dock's height and the view's kept, the
# dock floated while editing).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-steps-above-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-steps-above.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/sketch-steps-above.json" --save "$work/sketch-steps-above.mitcad" || exit 1
ui_start_display

# run_script <script> <layout>: the script in that layout on the design,
# until its end.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp "--chrome=$2" --open "$work/sketch-steps-above.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch steps above driver timed out ($1, $2)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail "the driver failed ($1, $2)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$2: $1 ran to its end"
}

# Fresh settings: the strip, In place of the timeline, the Timeline in the
# design window.
mkdir -p "$UI_CONFIG/Mitcad"
: > "$UI_CONFIG/Mitcad/Mitcad.conf"
run_script sketch-steps-above floating
ui_expect_log 'Sketch steps of Sketch1 above the timeline (over the view)' 'floating: the steps over the view above the strip'
ui_expect_log 'Sketch steps of Sketch1 above the timeline (hover)' 'floating: the steps above a hovered sketch'
ui_expect_log 'Sketch steps of Sketch1 above the timeline (selected)' 'floating: the steps above the selected sketch'
run_script sketch-steps-above-docked docked
ui_expect_log 'Sketch steps of Sketch1 above the timeline (at the top of the timeline' "docked: the steps at the top of the timeline's place"
ui_finish 'UI sketch steps above the timeline'
