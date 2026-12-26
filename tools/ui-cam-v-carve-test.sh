#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp core/model-cam/src/document/cam/typed_text.rs
# check-all sources: core/model-cam/src/document/cam.rs core/model/src/cam core/model-cam/src/cam core/cam/src/ops/vcarve.rs
# check-all sources: app/commands/FontInput.cpp app/sketch/FontFiles.cpp core/model/data/fonts
# check-all sources: tools/ui-scripts/cam-v-carve.mitcad-ui tools/ui-scripts/cam-v-carve.json tools/cli
# V-Carve's text and whole sketches (mitcad#5836; app/COMMANDS.md
# "V-Carve's whole sketches and typed text (mitcad#5836)"), the input
# script tools/ui-scripts/cam-v-carve.mitcad-ui on a block with a sketch
# text and a sketch of nested rectangles on its top and a router with a
# 90-degree engraver (tools/ui-scripts/cam-v-carve.json): the text picked
# whole with Preserve Order and a Flat Depth (its Flat Stepover shown), a
# typed text in a font file of Preferences' font folders, chosen from the
# Font list (mitcad#6177), placed on the block's top, typed texts saved
# without a font and in a missing one, the sketch picked whole in the
# Browser, generated, saved, closed and opened again, the sketch text
# edited and generated again, and Edit as Sketch of the typed text.
#
# UI_CHROME=floating runs it in the Floating layout in place of the Docked
# one (tools/ui-cam-v-carve-small-screen-test.sh).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-v-carve-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-v-carve.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-v-carve.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
mkdir -p "$WORK/fonts"
cp "$ROOT/core/model/data/fonts/LiberationSans-Regular.ttf" "$WORK/fonts/"
"$CLI" run "$here/ui-scripts/cam-v-carve.json" --save "$WORK/cam-v-carve.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp ${UI_CHROME:+"--chrome=$UI_CHROME"} --open "$WORK/cam-v-carve.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM V-Carve driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "V-Carves of a whole text, a typed text and a whole sketch, regenerated after reopen, Edit as Sketch"
ui_finish "UI CAM V-Carve: whole texts and sketches, typed text and Edit as Sketch"
