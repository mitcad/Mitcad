#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchOverlay.hpp app/sketch/HoverReveal.cpp
# check-all sources: app/sketch/HoverReveal.hpp app/sketch/SketchHoverReveal.cpp app/sketch/SketchController.cpp
# check-all sources: app/sketch/SketchController.hpp app/sketch/GlyphRows.cpp app/sketch/GlyphRows.hpp
# check-all sources: app/framework/TestDriverSketch.cpp core/sketch tools/cli
# check-all sources: tools/ui-scripts/sketch-hover-reveal-held.mitcad-ui tools/ui-scripts/sketch-hover-reveal-held.json
# The hover reveal of a sketch curve held while the pointer is on one of
# its revealed symbols drawn over another curve (mitcad#3707, cloud report
# #1333) through the real UI, the input script
# tools/ui-scripts/sketch-hover-reveal-held.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-hover-reveal-held.json): the
# revealed symbol and value are each seen and picked on their own, with
# Show constraints and Show dimensions on and with both off; resting on the
# symbol, where the view hovers the other curve, keeps the reveal; a click
# selects the constraint and Delete deletes it; the other curve takes over
# only once the pointer rests on it away from the symbol.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-hover-reveal-held-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-hover-reveal-held.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
# A rest of 1.5 s and a linger of 5 s: a loaded machine's steps stay in
# time, and the pointer rests on the symbol longer than a rest.
export MITCAD_TEST_REVEAL_MS=1500 MITCAD_TEST_REVEAL_LINGER_MS=5000
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-hover-reveal-held.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-hover-reveal-held.json" --save "$work/held.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/held.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch hover reveal held driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Sketch reveal clear: 2 symbol(s) and value(s) of c5 seen and picked on their own' 'the revealed symbol and value are each seen and picked'
ui_expect_log 'Sketch hover reveals c8: constraints none; dimensions none; hidden kinds shown: none' 'another curve takes over away from the symbols'
ui_expect_log 'Deleted k9' 'the revealed symbol over another curve is clicked and deleted'
ui_expect_log 'TestDriver: done' 'the hover reveal held on its symbols'
ui_finish 'UI sketch hover reveal held'
