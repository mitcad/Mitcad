#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The usability review's pictures on Linux (mitcad#2866, the Linux half of
# mitcad#2691's review): a one-off visual check, not a recurring test (its
# name is not ui-*-test.sh, so no check picks it up). The Gridfinity designs
# of tools/libraries/gridfinity are built into a library of the look's own
# (tools/libraries/script_designs.py, once: kept in <dir>/library for the
# next run), tagged and fetched, and the windows and panels that mitcad#2691
# and mitcad#2778 added or changed are captured in the Floating and the
# Docked layout, in a narrow and a wide main window (and dialog), on the
# light and the dark theme (Qt's GTK platform theme,
# MITCAD_TEST_COLOR_SCHEME), each as
#   <dir>/<window>-<layout>-<width>-<theme>.png
# with <layout> floating or docked, <width> narrow or wide, <theme> light or
# dark, and <window> one of
#   insert-from-library   Insert from Library on the Gridfinity Bin: its form
#                         in place of the size (the form's place 2)
#   placing-card          Place Component's card with the bin's options
#                         (mitcad#2778), the whole main window
#   edit-options-card     Edit Options as a tool card, opened by the
#                         Browser's gear on the bin dropped in at the origin
#                         (the form's place 3), the whole main window
#   configuration-panel   the Baseplate design opened: the Configuration
#                         panel with its form (the form's place 4), the whole
#                         main window
#   edit-parameters       Edit Parameters' User Parameters tab of the
#                         Baseplate: the groups and the parameters' new
#                         fields
#   edit-parameters-form  its Form tab (the form's place 1)
#   form-properties       Form Properties of the parameter Width
# (tools/ui-scripts/gridfinity-review-library.mitcad-ui and
# gridfinity-review-design.mitcad-ui drive the app; their logs as
# <dir>/<library|design>-<layout>-<width>-<theme>.log.)
#
# What to look for: a fresh reviewer who did not build the windows judges
# each picture against docs/ui-conventions.md (does it look good and
# balanced; does a first-time user see what to do; are the texts, the
# fields' widths, the sections and the buttons as the conventions say; is
# anything cut off in the narrow window; does the dark theme read well).
#
# Runs headless on Xvfb (see ui-test-lib.sh), a screen of 1920 x 1200.
# Usage: tools/ui-gridfinity-review-look.sh <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
export UI_SCREEN_WIDTH=${UI_SCREEN_WIDTH:-1920} UI_SCREEN_HEIGHT=${UI_SCREEN_HEIGHT:-1200}
. "$here/ui-test-lib.sh"

DIR=${1:?usage: tools/ui-gridfinity-review-look.sh <dir>}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
# The palettes of Qt's GTK platform theme: the generic one has no dark
# scheme (tools/ui-theme-test.sh).
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
export MITCAD_LIBRARIES_DIR=$DIR/cache
export GIT_CONFIG_NOSYSTEM=1 PYTHONDONTWRITEBYTECODE=1
lib=$DIR/library
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }

# The library: the three Gridfinity designs with every row, built once.
if [ ! -f "$lib/gridfinity/gridfinity-baseplate.mitcad" ]; then
  "$cli" library init "$lib" --id review-gridfinity --name "Gridfinity review" --license MIT > /dev/null ||
    ui_fail 'library init'
  python3 "$here/libraries/script_designs.py" --cli "$cli" --out "$lib" --designs "$here/libraries/gridfinity" \
    --work "$DIR/designs-work" --no-render > "$DIR/designs.log" 2>&1 ||
    { cat "$DIR/designs.log"; ui_fail 'script_designs.py failed'; }
  [ -d "$lib/.git" ] || g "$lib" init -q
  g "$lib" add -A
  g "$lib" commit -q -m 'Gridfinity designs'
  g "$lib" tag v1.0.0
fi
"$cli" library fetch "$lib" --libraries "$MITCAD_LIBRARIES_DIR" > "$DIR/fetch.log" 2>&1 ||
  { cat "$DIR/fetch.log"; ui_fail 'library fetch'; }
# The design the bin goes into: empty but for a parameter.
"$cli" run "$here/ui-scripts/library-form.json" --save "$DIR/empty.mitcad" > "$DIR/empty.log" 2>&1 ||
  { cat "$DIR/empty.log"; ui_fail 'mitcad-cli: the empty design'; }

export MITCAD_TEST_STEP_MS=100 MITCAD_TEST_WORK=$DIR REVIEW_SHOTS=$DIR

# run_script <library|design> <layout> <file>: the app on the file in the
# layout, driven by gridfinity-review-<script>.mitcad-ui to its end.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/gridfinity-review-$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome="$2" --open "$3"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  cp -f "$UI_LOG" "$DIR/$1-$REVIEW_VARIANT.log"
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1, $REVIEW_VARIANT: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail "$1, $REVIEW_VARIANT: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$1, $REVIEW_VARIANT: captured"
}

ui_start_display
for layout in floating docked; do
  for width in narrow wide; do
    if [ "$width" = narrow ]; then
      export REVIEW_MAIN_W=900 REVIEW_MAIN_H=700 REVIEW_DIALOG_W=560 REVIEW_DIALOG_H=600
    else
      export REVIEW_MAIN_W=1800 REVIEW_MAIN_H=1100 REVIEW_DIALOG_W=1100 REVIEW_DIALOG_H=820
    fi
    for theme in light dark; do
      export MITCAD_TEST_COLOR_SCHEME=$theme REVIEW_VARIANT=$layout-$width-$theme
      echo "--- $REVIEW_VARIANT"
      run_script library "$layout" "$DIR/empty.mitcad"
      cp -f "$lib/gridfinity/gridfinity-baseplate.mitcad" "$DIR/baseplate.mitcad"
      run_script design "$layout" "$DIR/baseplate.mitcad"
      for window in insert-from-library placing-card edit-options-card configuration-panel edit-parameters \
        edit-parameters-form form-properties; do
        [ -s "$DIR/$window-$REVIEW_VARIANT.png" ] || ui_fail "no picture $window-$REVIEW_VARIANT.png"
      done
      echo "ok   7 pictures of $REVIEW_VARIANT"
    done
  done
done
ui_finish "Gridfinity review pictures in $DIR"
