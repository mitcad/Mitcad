#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/CutterChoice.cpp app/commands/CutterChoice.hpp app/commands/DogboneCommands.cpp app/commands/KerfCutsCommands.cpp
# check-all sources: app/framework/PickerComboBox.cpp app/cam/CamToolLibraryDialog.cpp
# check-all sources: core/model-cam/src/document/cam/cutters.rs core/model/src/features/cutter.rs core/model/src/features/dogbone.rs tools/cli
# check-all sources: tools/ui-scripts/cutter-choice.mitcad-ui tools/ui-scripts/cutter-choice.json
# The Tool choice of the commands that ask for a cutter's sizes
# (mitcad#7226): the input script tools/ui-scripts/cutter-choice.mitcad-ui
# (shared with Windows and macOS; it says what it does) in Dogbone and Kerf
# Cuts, on a design and a tool library mitcad-cli makes from
# tools/ui-scripts/cutter-choice.json, once in the light and once in the
# dark color scheme (Qt's GTK platform theme). The pictures stay in
# build/ui-cutter-choice-pictures (UI_PICTURES):
# cutter-choice-<scheme>-{picker,shorter,new-sizes,kerf-cuts}.png. To look
# for in them: the picker's groups by place, the remark beside the short
# tool, the panel's notes whole and readable.
# Usage: tools/ui-cutter-choice-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
ROOT=$(cd "$here/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cutter-choice.XXXXXX")
PICTURES=${UI_PICTURES:-$ROOT/build/ui-cutter-choice-pictures}
mkdir -p "$PICTURES"
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$PICTURES
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME
ui_start_display
for scheme in light dark; do
  export MITCAD_CAM_LIBRARY_DIR=$WORK/$scheme/cam-library
  mkdir -p "$MITCAD_CAM_LIBRARY_DIR"
  "$CLI" run "$here/ui-scripts/cutter-choice.json" --save "$WORK/$scheme/part.mitcad" > "$WORK/setup.log" 2>&1 || {
    cat "$WORK/setup.log" >&2
    exit 1
  }
  MITCAD_TEST_COLOR_SCHEME=$scheme MITCAD_TEST_INPUT=$here/ui-scripts/cutter-choice.mitcad-ui \
    MITCAD_TEST_STEP_MS=50 MITCAD_TEST_SETTLE_MS=100 \
    ui_start_app --ui=qt --no-mcp --open "$WORK/$scheme/part.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "cutter choice driver timed out ($scheme)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$scheme: tools of the design and the library chosen in Dogbone and Kerf Cuts"
done
echo "PASS: the Tool choice (pictures in $PICTURES)"
