#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch/SketchController.cpp app/sketch/SketchView.hpp
# check-all sources: app/framework/Ribbon.cpp app/framework/CommandSearch.cpp app/framework/CommandRegistry.cpp
# check-all sources: app/resources/layout/default.json tools/cli
# check-all sources: core/model-api/src/drawing_sketches.rs core/model-api/src/drawing_annotations.rs
# check-all sources: tools/ui-scripts/drawing-sketch-other-tools.mitcad-ui tools/ui-scripts/drawing-sketch-other-tools.json
# The drawing's own tools chosen while a drawing sketch is open in the
# Design sketch editor (mitcad#6819) through the real UI, the input script
# tools/ui-scripts/drawing-sketch-other-tools.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drawing-sketch-other-tools.json: a
# plate with a hole, its top view at 2:1 with the empty Sketch1), with the
# Drawing tab out of sight while the sketch is open (mitcad#6869): Center
# Mark from the command search, Text by its key, Section View from the
# view's right-click menu and Model Space View each finish the open sketch
# first and are then on; the center mark and the text are made by clicks on
# the sheet, and a later Cancel Sketch leaves them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sketch-other-tools-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-sketch-other-tools.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drawing-sketch-other-tools.json" --save "$work/other-tools.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sketch-other-tools.mitcad-ui
ui_start_display
# A key for Text, as Keyboard Shortcuts saves it: F7, which no command has
# (as in ui-drawing-fit-test.sh).
mkdir -p "$UI_CONFIG/Mitcad"
printf '\n[shortcuts]\ndrawing.text=F7\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_app --ui=qt --no-mcp --open "$work/other-tools.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drawing sketch other tools driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Ribbon tab DRAWING out of sight' 'the Drawing tab hidden while the sketch is open'
ui_expect_log 'Command search chose drawing.center_mark' 'Center Mark chosen in the command search'
ui_expect_log 'Drawing sketch left for Center Mark: Sketch1' 'the sketch finished when Center Mark was chosen'
ui_expect_log '"type":"center_mark"' 'the center mark made by a click on the sheet'
ui_expect_log 'Drawing sketch left for Text: Sketch1' 'the sketch finished when Text was chosen'
ui_expect_log 'Drawing sketch left for Section View: Sketch1' 'the sketch finished from the view'"'"'s menu'
ui_expect_log 'Drawing sketch cancelled: Sketch1' 'Cancel Sketch'
ui_expect_log 'Drawing sketch left for modelspaceview: Sketch1' 'the sketch finished when Model Space View was chosen'
ui_expect_log 'TestDriver: done' 'the tools got the clicks'
ui_finish 'UI drawing sketch other tools'
