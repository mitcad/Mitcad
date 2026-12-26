#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/view/ViewController.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: tools/ui-scripts/drafting-background.mitcad-ui tools/ui-scripts/drafting-background.json
# The backgrounds of 2D drafting (mitcad#5227): the shared input script
# tools/ui-scripts/drafting-background.mitcad-ui of
# tools/ui-drafting-background-test.sh in the Qt frontend, where
# Preferences is the Settings window (no OK, a change saved as it is
# made), on the Light theme: the line in black on the theme's background;
# Model space background #202020 and Sheet paper #fff0c0 chosen, the
# line's ink white along it and the chosen background beside it, the
# sheet's paper in its color; both back to their defaults; the Theme
# changed to Dark and back with the sheet shown, the area round its paper
# following (mitcad#6869).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-background-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-background.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
# The Theme Light. On macOS Qt names the settings folder by the
# organization domain (main.cpp).
mkdir -p "$MITCAD_SETTINGS_DIR/mitcad.org"
printf '[appearance]\ntheme=light\n' > "$MITCAD_SETTINGS_DIR/mitcad.org/Mitcad.ini"
# The shared script. The color dialog's HTML field is focused by its name:
# macOS has no Alt mnemonics, so the label's Alt+H reaches no field there.
script=$UI_OUT/drafting-background.mitcad-ui
awk '/^key alt\+h$/ { print "focus-widget qt_colorname_lineedit"; next }
  { print }' \
  "$here/ui-scripts/drafting-background.mitcad-ui" > "$script" || exit 1
# Preferences is the Settings window here (no OK): Cmd+W closes it, as in
# ui-macos-hover-color-test.sh. --no-native-dialogs: the Qt color dialog
# with its HTML field, which the script types into.
export MITCAD_TEST_PREFERENCES_DONE=ctrl+w
MITCAD_TEST_INPUT=$script \
  ui_run_app drafting-background --ui=qt --no-native-dialogs --no-recovery --no-mcp \
  --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drafting background #202020 \(chosen\), ink #ffffff$' 'the dark model space background drawn, the ink white'
ui_expect_log '^Drawing sheet backgrounds: paper #fff0c0, ' 'the paper in the chosen color'
ui_expect_log '^Preferences: drafting backgrounds model theme, paper white, workspace theme$' 'the defaults again'
ui_expect_log '^Drawing sheet painted \(theme\): ' 'the sheet painted again when the theme changed'
ui_expect_log '^TestDriver: done' 'the drafting areas followed the backgrounds'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting background'
