#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/TraceImageCommands.cpp app/commands/SketchCommands.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/Command.hpp app/framework/TestDriver.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchCommandPicks.cpp app/sketch/SketchOverlay.cpp
# check-all sources: app/MainWindowSelection.cpp app/resources/layout/default.json
# check-all sources: core/image-trace core/sketch/src/trace_fit.rs core/model-commands/src/document/image_trace.rs
# check-all sources: core/model-api/src/image_references.rs tools/cli
# check-all sources: tools/ui-scripts/trace-image.mitcad-ui tools/ui-scripts/trace-image.json
# Trace Image (mitcad#2674) through the real UI on a design that mitcad-cli
# makes (tools/ui-scripts/trace-image.json: two images of a dark plate on
# white paper on XY and an empty sketch on XY): each mode of the sketch's
# Trace Image (Whole Image, Region by a box and by painting, Magnetic
# closed by a click on its start and ended by a double-click, Brush
# Corridor), an image chosen by a click in the view, Backspace, and a trace
# that finds nothing refused in words. The steps are
# tools/ui-scripts/trace-image.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-trace-image-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-trace-image.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/trace-image.mitcad-ui
"$cli" run "$here/ui-scripts/trace-image.json" --save "$work/images.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/images.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Trace Image driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Traced Image1 (whole): 4 lines, 0 arcs, 0 circles, 0 splines, 1 closed' \
  'the whole image traced into one closed outline of four lines'
ui_expect_log 'Trace Image image picked in the view: Image2' 'a click on the other image chose it'
ui_expect_log 'Trace Image magnetic path closed: 4 points' 'a click on its first point closed the magnetic path'
ui_expect_log 'Trace Image magnetic path ended: 2 points' 'a double-click ended the magnetic path'
ui_expect_log 'TestDriver: done' 'every mode of Trace Image traced the plate'
ui_finish 'UI Trace Image'
