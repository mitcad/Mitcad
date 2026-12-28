#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ParameterPicker.cpp app/framework/CommandSessionPicks.cpp
# check-all sources: app/printing/MainWindowPaperPrint.cpp app/printing/PrintPanel.cpp
# check-all sources: app/sketch/SketchOffsetLabels.cpp app/sketch/SketchOverlay.cpp app/sketch/SketchModel.cpp
# check-all sources: core/sketch/src/offset_labels.rs app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-offset-distance-labels.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-offset-distance-labels.json
# An offset of a rounded rectangle shows its distance once in the parameter
# picker and on the printed sketch, a Two Sides offset each of its two
# (mitcad#7208), through the real UI on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-offset-distance-labels.json). One start of the
# app; the steps are tools/ui-scripts/sketch-offset-distance-labels.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-offset-distance-labels-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-offset-distance-labels.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-offset-distance-labels.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-offset-distance-labels.json" --save "$work/labels.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/labels.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'offset distance labels driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'each offset distance has one label in the picker and on the printed sketch'
ui_finish 'UI sketch offset distance labels'
