#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchOverlay.hpp app/sketch/HoverReveal.cpp
# check-all sources: app/sketch/HoverReveal.hpp app/sketch/SketchHoverReveal.cpp app/sketch/SketchController.cpp
# check-all sources: app/sketch/SketchController.hpp app/sketch/SketchPalette.cpp app/commands/SketchCommands.cpp
# check-all sources: app/framework/TestDriverSketch.cpp core/sketch tools/cli
# check-all sources: tools/ui-scripts/sketch-hover-reveal.mitcad-ui tools/ui-scripts/sketch-hover-reveal.json
# The constraints and dimensions of the sketch curve or point the pointer
# rests on (mitcad#3205, GitHub mitcad/Mitcad#782) and Hide/Show
# Constraints and Dimensions (A in sketches) through the real UI, the input
# script tools/ui-scripts/sketch-hover-reveal.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-hover-reveal.json): a quick pass
# over the lines reveals nothing; a rest on a line or a point highlights
# only its own constraints and dimensions, a relation shared with another
# line or point included (a line's also those of its end points), and draws those the Sketch Palette hides; the
# pointer reaches a revealed value, which a click selects and a
# double-click edits; leaving them, a tool, a drag and Finish Sketch end
# the reveal, and the palette's boxes stay as they were; A steps
# through both hidden, dimensions only, constraints only and both shown
# (mitcad#6970, GitHub mitcad/Mitcad#1978), also on from a change in the
# palette, the boxes following, while a value field takes the letter as text.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-hover-reveal-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-hover-reveal.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
# A rest of 1.5 s and a linger of 5 s: a loaded machine's steps stay a
# quick pass, and a click on a revealed value comes in time.
export MITCAD_TEST_REVEAL_MS=1500 MITCAD_TEST_REVEAL_LINGER_MS=5000
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-hover-reveal.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-hover-reveal.json" --save "$work/reveal.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/reveal.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch hover reveal driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Sketch hover reveals c5: constraints k11 k12; dimensions k13 k15; hidden kinds shown: none' 'a rest on a line highlights its own'
ui_expect_log 'Sketch hover reveals p9: constraints none; dimensions k15' 'a rest on a point shows the distance it shares'
ui_expect_log 'Sketch hover reveals c8: constraints k12; dimensions k14; hidden kinds shown: constraints dimensions' 'hidden kinds are drawn for the rest'
ui_expect_log 'Dimension k14 = 45 ' 'a revealed value is edited'
ui_expect_log 'ended (a tool started)' 'a tool ends the reveal'
ui_expect_log 'ended (a drag started)' 'a drag ends the reveal'
ui_expect_log 'ended (the sketch ended)' 'Finish Sketch ends the reveal'
ui_expect_log 'TestDriver: done' 'the hover reveal and Hide/Show Constraints and Dimensions'
ui_finish 'UI sketch hover reveal'
