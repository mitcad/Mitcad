#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp
# check-all sources: app/sketch/SketchPalette.cpp app/sketch/SketchHoverReveal.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-show-annotations.json
# check-all sources: tools/ui-scripts/sketch-show-annotations.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-show-annotations-restart.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-show-annotations-reopen.mitcad-ui
# The Sketch Palette's Show dimensions and Show constraints are saved for
# the next start (mitcad#5365, GitHub mitcad/Mitcad#1718), three starts on
# one settings profile, on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-show-annotations.json). First start, Floating
# (sketch-show-annotations.mitcad-ui): the untouched profile opens with
# both checked; both unchecked and saved; a second design window
# (other.mitcad) opens with both unchecked, and a change in either window is
# followed by the other. Second start, Docked
# (sketch-show-annotations-restart.mitcad-ui): both still unchecked, no
# value and no symbol drawn; A steps through dimensions only, constraints
# only and both (mitcad#6970), each saved. Third start, Floating
# (sketch-show-annotations-reopen.mitcad-ui): both checked, drawn.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-show-annotations-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-show-annotations.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/sketch-show-annotations.json" --save "$work/annotations.mitcad" || exit 1
"$cli" run "$here/ui-scripts/sketch-show-annotations.json" --save "$work/other.mitcad" || exit 1
ui_start_display

# run <script> <layout>: the script from its start to its end.
run() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp "--chrome=$2" --open "$work/annotations.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch show annotations driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

echo "=== First start (Floating)"
run sketch-show-annotations floating
ui_expect_log 'Sketch Sketch1 opens with Show dimensions on' 'an untouched profile opens with Show dimensions checked'
ui_expect_log 'Sketch Sketch1 opens with Show constraints on' 'an untouched profile opens with Show constraints checked'
ui_expect_log 'Show dimensions off' 'the palette hides the dimensions'
ui_expect_log 'Show constraints off' 'the palette hides the constraints'
ui_expect_log 'Sketch Sketch1 opens with Show dimensions off' 'a second design window follows the choice'
ui_expect_log 'TestDriver: done' 'both saved off; two windows agree after a change in either'

echo "=== Second start (Docked)"
run sketch-show-annotations-restart docked
ui_expect_log 'Sketch Sketch1 opens with Show dimensions off' 'the next start keeps the dimensions hidden'
ui_expect_log 'Sketch Sketch1 opens with Show constraints off' 'the next start keeps the constraints hidden'
ui_expect_log 'Sketch dimensions shown, constraints hidden' 'A shows the dimensions only'
ui_expect_log 'Sketch dimensions hidden, constraints shown' 'the next A the constraints only'
ui_expect_log 'Sketch dimensions shown, constraints shown' 'the next A both'
ui_expect_log 'TestDriver: done' 'saved: unchecked at the next start, nothing of them drawn; A saved'

echo "=== Third start (Floating)"
run sketch-show-annotations-reopen floating
ui_expect_log 'Sketch Sketch1 opens with Show dimensions on' 'the start after that shows the dimensions'
ui_expect_log 'Sketch Sketch1 opens with Show constraints on' 'the start after that shows the constraints'
ui_expect_log 'TestDriver: done' 'saved: checked at the next start'
ui_finish 'UI sketch show annotations'
