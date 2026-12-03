#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The pictures of an interface language's layout (mitcad#2779), for a
# review of a translation's captions: a one-off visual check, not a
# recurring test (its name is not ui-*-test.sh, so no check picks it up).
# MitCad starts with --language <code> in the Floating layout and in the
# Docked one, the toolbar's labels under the icons (both layouts' default),
# and tools/ui-scripts/look-language-layout.mitcad-ui shows each view while
# the screen is saved:
#   <dir>/<code>-<layout>-ribbon.png        the window with its ribbon
#   <dir>/<code>-<layout>-panel.png         the Box panel
#   <dir>/<code>-<layout>-dialog.png        the Appearances dialog
#   <dir>/<code>-<layout>-preferences.png   Preferences, its General page
#   <dir>/<code>-<layout>-languages.png     Preferences' language list open
# Preferences and its open language list also as their widgets draw them
# (the app saves these, mitcad#2851):
#   <dir>/<code>-<layout>-preferences-grab.png
#   <dir>/<code>-<layout>-languages-grab.png
# Look at these two for Preferences: on the hidden display, with no window
# manager, the screen's pictures of Preferences come out black although the
# log's "screenshot-dialog of QDialog ..., exposed yes" line says the display
# exposed its window (seen in German, mitcad#2851; why is not known).
# The app's log is saved as <dir>/<code>-<layout>.log.
#
# What to look for: no caption, label, choice or button text cut or
# elided ("…") where the English one is whole.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-language-look.sh <code> <dir>

source "$(dirname "$0")/ui-test-lib.sh"

CODE=${1:?usage: tools/ui-language-look.sh <code> <dir>}
DIR=${2:?usage: tools/ui-language-look.sh <code> <dir>}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)
trap 'ui_cleanup' EXIT
export MITCAD_TEST_INPUT
MITCAD_TEST_INPUT=$(cd "$(dirname "$0")" && pwd)/ui-scripts/look-language-layout.mitcad-ui
export MITCAD_TEST_STEP_MS=100

# shot marker name: when the script's step "sleep <marker>" has started
# (within a minute: Preferences may take long to open on a loaded machine),
# the screen as <dir>/<code>-<layout>-<name>.png, a second and a half into
# the step's five seconds. No ui_sync: its key would reach the open list.
shot() {
  local started=0
  for _ in $(seq 1 300); do
    if grep -qE -- "TestDriver: line [0-9]+: sleep $1\$" "$UI_LOG"; then
      started=1
      break
    fi
    ui_crashed && ui_fail "$CODE, $layout: the app ended before the $2 picture"
    sleep 0.2
  done
  [ "$started" = 1 ] || ui_fail "$CODE, $layout: the $2 picture's step did not start"
  sleep 1.5
  ui_capture "$DIR/$CODE-$layout-$2.png" || ui_fail "$CODE, $layout: the $2 picture was not saved"
  echo "ok   $DIR/$CODE-$layout-$2.png"
}

ui_start_display
for layout in floating docked; do
  echo "--- $CODE, the ${layout^} layout"
  # Where the script saves the pictures it grabs itself.
  export MITCAD_LOOK_SHOT="$DIR/$CODE-$layout"
  ui_start_app --ui=qt --no-mcp --language="$CODE" --chrome="$layout"
  ui_expect_log "Language: $CODE " "$CODE, $layout: started in the language"
  # No hover over a button (its tooltip) in the pictures.
  xdotool mousemove 5000 5000
  shot 5001 ribbon
  shot 5002 panel
  shot 5003 dialog
  shot 5004 preferences
  shot 5005 languages
  ui_expect_log 'TestDriver: done' "$CODE, $layout: the script's steps"
  for grab in preferences-grab languages-grab; do
    [ -s "$MITCAD_LOOK_SHOT-$grab.png" ] || ui_fail "$CODE, $layout: the $grab picture was not saved"
    echo "ok   $MITCAD_LOOK_SHOT-$grab.png"
  done
  cp -f "$UI_LOG" "$DIR/$CODE-$layout.log"
  ui_crashed && ui_fail "the application crashed"
  ui_stop_app
done
ui_finish "$CODE layout pictures in $DIR"
