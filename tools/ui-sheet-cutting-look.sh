#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Pictures of the windows of sheet cutting (mitcad#7222): a one-off visual
# check, not a recurring test (its name is not ui-*-test.sh, so no check
# picks it up). Runs tools/ui-scripts/sheet-cutting.mitcad-ui, the script of
# tools/ui-sheet-cutting-test.sh, on its design in the Floating and the
# Docked layout, light and dark (Qt's GTK platform theme,
# MITCAD_TEST_COLOR_SCHEME), and saves in <dir>/<layout>-<theme>/:
#   nest-flat-patterns-mm.png  nest-flat-patterns-in.png
#   cut-sheet-mm.png           cut-sheet-in.png
#   cut-sheet-out-of-date.png  nest-components-in.png
#   cutting-program-in.png     nest-parts-mm.png  nest-parts-in.png
# and the app's log as <dir>/<layout>-<theme>.log.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-cutting-look.sh <dir>

source "$(dirname "$0")/ui-test-lib.sh"

DIR=${1:?usage: tools/ui-sheet-cutting-look.sh <dir>}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)
HERE=$(cd "$(dirname "$0")" && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The palettes of Qt's GTK platform theme: the generic one has no dark
# scheme (tools/ui-theme-test.sh).
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
trap 'ui_cleanup' EXIT
"$CLI" run "$HERE/ui-scripts/sheet-cutting.json" --save "$DIR/sheet-cutting.mitcad" > "$DIR/cli.log" 2>&1 ||
  { cat "$DIR/cli.log"; ui_fail "mitcad-cli"; }
export MITCAD_TEST_WORK=$DIR MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$HERE/ui-scripts/sheet-cutting.mitcad-ui
ui_start_display
for layout in floating docked; do
  for theme in light dark; do
    export MITCAD_TEST_COLOR_SCHEME=$theme MITCAD_TEST_LOOK_DIR=$DIR/$layout-$theme
    mkdir -p "$MITCAD_TEST_LOOK_DIR"
    cp -f "$DIR/sheet-cutting.mitcad" "$DIR/sheet-cutting-$layout-$theme.mitcad"
    ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$DIR/sheet-cutting-$layout-$theme.mitcad"
    for _ in $(seq 1 450); do
      kill -0 "$UI_RUNNER" 2> /dev/null || break
      sleep 0.2
    done
    cp -f "$UI_LOG" "$DIR/$layout-$theme.log"
    kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the script timed out ($layout, $theme)"; exit 1; }
    wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
    UI_RUNNER=""
    ui_expect_log 'TestDriver: done' "the pictures of $layout, $theme"
  done
done
ui_finish "Sheet cutting pictures in $DIR"
