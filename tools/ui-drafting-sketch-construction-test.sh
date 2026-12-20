#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch/SketchClipboard.cpp app/sketch/SketchClipboardData.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_sketch.rs core/drafting/src/sketch_interop.rs core/drafting/src/clipboard.rs core/sketch/src/dxf.rs
# check-all sources: tools/ui-scripts/drafting-sketch-construction.mitcad-ui tools/ui-scripts/drafting-sketch-construction.json
# A sketch's construction geometry through a drawing and back
# (mitcad#5190) through the real UI, the shared input script
# tools/ui-scripts/drafting-sketch-construction.mitcad-ui (also run by
# tools/ui-windows-drafting-sketch-construction-test.ps1 and
# tools/ui-macos-drafting-sketch-construction-test.sh) on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-sketch-construction.json):
# a sketch's construction line and center line, copied into a drawing, and
# a circle of the drawing's own on the layer construction are copied by
# CopyBase and pasted by the sketch's Paste: the lines come back as a
# construction line and a center line, the circle as profile geometry.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-sketch-construction-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-sketch-construction.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-sketch-construction.json" --save "$work/construction.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-sketch-construction.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/construction.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting sketch construction driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drafting clip copied: 3 entities' 'CopyBase copied the two lines and the circle'
ui_expect_log 'Paste preview: 2 construction curve(s), 0 construction point(s)' "the preview shows the sketch's construction geometry as such"
ui_expect_log '3 curve(s), 5 point(s), 0 text(s) of a drawing, 0 left out' "the sketch's Paste placed the drawing's copy"
ui_expect_log 'Pasted as construction: 1 curve(s), 1 center line(s), 0 point(s)' 'the construction line and the center line came back as such'
ui_expect_log 'TestDriver: done' "a sketch's construction geometry through a drawing and back"
ui_finish 'UI drafting sketch construction'
