#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp app/sketch/DrawTools.cpp
# check-all sources: app/sketch/Sketch3dPalette.cpp app/sketch/Sketch3dPalette.hpp app/sketch/Sketch3dTools.cpp
# check-all sources: app/framework/HistoryKeys.cpp app/framework/HistoryKeys.hpp app/framework/KeyPosition.cpp
# check-all sources: app/framework/ShortcutSequenceWait.cpp app/MainWindow.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-field-undo.mitcad-ui tools/ui-scripts/sketch-field-undo.json
# Undo and Redo by their keys while a drawing tool's value field has the
# keyboard (mitcad#7294, GitHub mitcad/Mitcad#2015) through the real UI, the
# shared input script tools/ui-scripts/sketch-field-undo.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/sketch-field-undo.json):
# with two lines drawn in one chain and nothing typed, Ctrl+Z ends the chain
# and takes the second line back, Ctrl+Y and Ctrl+Shift+Z bring it again; a
# typed field undoes its own text and nothing of the sketch; the same key
# over 2-Point Rectangle's field, of a Russian layout, and over a 3D
# sketch's field.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-field-undo-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-field-undo.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-field-undo.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-field-undo.json" --save "$work/field-undo.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/field-undo.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch field undo driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Undo and Redo by their keys over an untouched value field'
ui_finish 'UI sketch field undo'
