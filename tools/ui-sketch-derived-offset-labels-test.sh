#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchOffsetLabels.cpp app/sketch/SketchOverlay.cpp app/sketch/ShownDimensions.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchItemList.cpp app/sketch/SketchModel.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-derived-offset-labels.mitcad-ui tools/ui-scripts/sketch-derived-offset-labels.json
# The distance labels of offsets of an ellipse (mitcad#7206, GitHub
# mitcad/Mitcad#2005) through the real UI, on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-derived-offset-labels.json: an ellipse and its
# Symmetric offset by 7 mm): one label for the pair, one for an Offset of
# its outer copy by 5 mm, each edited by a double-click and undone in one
# step, and both drawn on the finished sketch with Show Dimensions. The
# steps are tools/ui-scripts/sketch-derived-offset-labels.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-derived-offset-labels-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-derived-offset-labels.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$work}
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-derived-offset-labels.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-derived-offset-labels.json" --save "$work/derived-offset-labels.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/derived-offset-labels.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'derived offset labels driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the distances of an ellipse's offsets are shown, edited and undone by their labels"
ui_finish 'UI sketch distance labels of offsets of an ellipse'
