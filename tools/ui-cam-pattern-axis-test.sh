#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamPattern.cpp app/cam/CamPatterns.cpp app/cam/CamPatterns.hpp
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamStock.cpp app/cam/CamToolpaths.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp tools/cli
# check-all sources: core/cam/src/pattern.rs core/model/src/cam core/model-cam/src/document/cam/patterns.rs core/model-cam/src/document/cam.rs
# check-all sources: tools/ui-scripts/cam-pattern-axis.mitcad-ui tools/ui-scripts/cam-pattern-axis.json
# check-all sources: app/framework/PickerComboBox.cpp app/framework/PickerComboBox.hpp
# check-all sources: tools/ui-scripts/cam-pattern-choice-fit.mitcad-ui
# Toolpath patterns by picks in the view (mitcad#7227; app/COMMANDS-3.md
# "Toolpath patterns"), the input script
# tools/ui-scripts/cam-pattern-axis.mitcad-ui on
# tools/ui-scripts/cam-pattern-axis.json: a row along a picked edge, its
# quantity a parameter, then the same operations round a pin's axis, the
# copies and their stock shown while the panel is open, in the default
# layout of the tests (Docked). Picked Direction is shown whole in Direction
# 1 and 2 there and, in a second start with
# tools/ui-scripts/cam-pattern-choice-fit.mitcad-ui, in the Floating layout
# (mitcad#7484). Pictures of the panel and the view, light and dark, go to
# MITCAD_UI_LOG_DIR where it is set.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-pattern-axis-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-pattern-axis.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
# Qt's GTK platform theme gives the palettes: the generic one has no dark
# scheme and ignores the script's color-scheme request, so that the view,
# whose background follows the theme, stays light.
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-pattern-axis.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
keep_pictures() {
  [ -n "${MITCAD_UI_LOG_DIR:-}" ] || return 0
  for shot in "$WORK"/pattern-*.png; do
    [ -s "$shot" ] && cp -f "$shot" "$MITCAD_UI_LOG_DIR/cam-pattern-axis.$(basename "$shot")"
  done
  return 0
}
"$CLI" run "$here/ui-scripts/cam-pattern-axis.json" --save "$WORK/cam-pattern-axis.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
# Runs the script MITCAD_TEST_INPUT names to its end; more arguments go to
# the application.
run_script() {
  ui_start_app --ui=qt --no-mcp "$@" --open "$WORK/cam-pattern-axis.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { keep_pictures; ui_fail "CAM pattern axis driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { keep_pictures; cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}
run_script
keep_pictures
ui_expect_log 'TestDriver: done' "a row along a picked edge, its quantity a parameter, and copies turned about a picked axis"
for shown in direction axis; do
  cmp -s "$WORK/pattern-$shown-light.png" "$WORK/pattern-$shown-dark.png" &&
    ui_fail "$shown: the dark picture is the same as the light one"
done
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-pattern-choice-fit.mitcad-ui
run_script --chrome=floating
ui_expect_log 'TestDriver: done' "Picked Direction whole in Direction 1 and in Direction 2 in the Floating layout"
ui_finish "UI CAM pattern axis: toolpath patterns along a picked edge and round a picked axis"
