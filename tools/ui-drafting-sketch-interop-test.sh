#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch/SketchClipboard.cpp app/sketch/SketchClipboardData.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_sketch.rs core/model-api/src/sketch_clipboard.rs core/model-api/src/drafting_clip.rs core/drafting/src/sketch_interop.rs core/drafting/src/clipboard.rs core/sketch/src/dxf.rs
# check-all sources: tools/ui-scripts/drafting-sketch-interop.mitcad-ui tools/ui-scripts/drafting-sketch-interop.json
# Sketch interop of 2D drafting (mitcad#4754) through the real UI, the
# shared input script tools/ui-scripts/drafting-sketch-interop.mitcad-ui
# (also run by tools/ui-windows-drafting-sketch-interop-test.ps1 and
# tools/ui-macos-drafting-sketch-interop-test.sh) on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-sketch-interop.json: Sketch1
# with a line, Drawing1 with a circle on its sheet): a line copied in the
# sketch is pasted by the drawing's PasteClip, and a circle copied by
# CopyBase in the drawing is pasted by the sketch's Paste, each one undo
# step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-sketch-interop-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-sketch-interop.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-sketch-interop.json" --save "$work/interop.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-sketch-interop.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/interop.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting sketch interop driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drafting clip given from a sketch: 1 entities' "the sketch's copy given to the command line as a drafting clip"
ui_expect_log '"undo":"PasteClip in the paper space of Sheet1 of Drawing1"' "PasteClip pasted the sketch's line as one undo step"
ui_expect_log 'TestDriver: model text entity.end = [120,100]' "the sketch's line pasted at the typed point"
ui_expect_log 'Drafting clip copied: 1 entities' 'CopyBase copied the circle'
ui_expect_log '1 curve(s), 1 point(s), 0 text(s) of a drawing, 0 left out' "the sketch's Paste placed the drawing's circle"
ui_expect_log 'TestDriver: done' 'copied from a sketch into a drawing and back'
ui_finish 'UI drafting sketch interop'
