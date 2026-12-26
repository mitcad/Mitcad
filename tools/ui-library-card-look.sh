#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The pictures of Insert from Library without options and of Place Component's
# card for a component without a mount frame (mitcad#6923) for their reviewer,
# not a recurring test (its name is not ui-*-test.sh, so no check picks it
# up). On two screens (1366 x 768 and 1920 x 1080), in the Floating and the
# Docked layout, on the light and the dark theme (Qt's GTK platform theme,
# MITCAD_TEST_COLOR_SCHEME):
#   <dir>/window-<screen>-<layout>-<theme>.png  the whole screen, the window at
#                                               the size it opens at
#   <dir>/card-<screen>-<layout>-<theme>.png    the whole screen, the card with
#                                               the sizes of a component
#                                               without a mount frame
# The app's log as <dir>/look-<screen>-<layout>-<theme>.log.
#
# What to look for: the window whole on the screen and centered, the room
# given to the tiles, no size, filter, designation or articles in its
# details; the card without Place On, Mount Frame, Rotate, Offset, Flip and
# Show Origins, its fields in one column, the designation and Supplier
# Articles under them, nothing cut, the component at the origin.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-library-card-look.sh <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
DIR=${1:?usage: tools/ui-library-card-look.sh <dir>}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)

# One run of the script for each screen: a hidden display has one size.
if [ -z "${2:-}" ]; then
  status=0
  for screen in 1366x768 1920x1080; do
    UI_SCREEN_WIDTH=${screen%x*} UI_SCREEN_HEIGHT=${screen#*x} bash "$here/ui-library-card-look.sh" "$DIR" "$screen" ||
      status=1
  done
  ls "$DIR"
  exit $status
fi

SCREEN=$2
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
# The palettes of Qt's GTK platform theme: the generic one has no dark
# scheme (tools/ui-theme-test.sh).
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
export MITCAD_LIBRARIES_DIR=$DIR/cache

# The Spacer and the Block without mount frames, and the parts library's
# fasteners for a grid of tiles.
bash "$here/ui-scripts/library-card-library.sh" "$CLI" "$DIR" || ui_fail "the library of the card"
if [ ! -f "$DIR/fasteners/mitcad-library.json" ]; then
  python3 "$here/libraries/make-fastener-library.py" --cli "$CLI" --out "$DIR/fasteners" --sizes M5,M6 \
    --version 1.0.0 --no-render --commit > "$DIR/generator.log" 2>&1 || { cat "$DIR/generator.log"; ui_fail "the generator failed"; }
fi
"$CLI" library fetch "$DIR/fasteners" --libraries "$MITCAD_LIBRARIES_DIR" > "$DIR/fetch.log" 2>&1 ||
  { cat "$DIR/fetch.log"; ui_fail "the library fetch failed"; }

# shot name: the whole screen as <dir>/<name>-<variant>.png, the mouse away
# (no hover, no tooltip).
shot() {
  xdotool mousemove 5000 5000
  ui_wait_idle
  ui_sync
  sleep 2
  xwd -root -silent > "$DIR/screen.xwd"
  python3 "$here/xwd2png.py" "$DIR/screen.xwd" "$DIR/$1-$variant.png"
  echo "ok   $DIR/$1-$variant.png"
}

ui_start_display
for layout in floating docked; do
  for theme in light dark; do
    variant=$SCREEN-$layout-$theme
    echo "--- $variant"
    MITCAD_TEST_COLOR_SCHEME=$theme ui_start_app --no-native-dialogs --chrome=$layout --open "$DIR/empty.mitcad"
    ui_expect_log "Window style: $theme, " "the window's style is $theme"
    ui_mark
    ui_step "Insert from Library (command search)" ui_command "Insert from Library"
    ui_focus_dialog '^Insert from Library$'
    ui_expect_new "Library browser window opened at " "the window's size logged"
    grep "^Library browser window opened at " "$UI_LOG" | tail -1
    ui_step "search hexagon"                 xdotool type --delay 40 "hexagon"
    ui_expect_new "Library browser selected mitcad-parts/" "a fastener selected"
    shot window
    ui_mark
    ui_step "search the Spacer"              eval 'ui_key alt+s; ui_sync; ui_key ctrl+a; xdotool type --delay 40 "Spacer"'
    ui_expect_new "Library browser selected test-card/spacer: version " "the Spacer selected"
    ui_mark
    ui_step "Insert (Alt+I)"                 ui_key alt+i
    ui_focus_main
    ui_expect_new "Placing options Size at " "the card with its sizes"
    ui_step "Size L"                         ui_choose_text "Placing options Size" "L"
    ui_expect_new "Placing options size Long" "the size with an article"
    shot card
    ui_step "close the card (Escape)"        ui_key Escape
    cp -f "$UI_LOG" "$DIR/look-$variant.log"
    ui_crashed && ui_fail "the application crashed"
    ui_stop_app
  done
done
ui_finish "Insert from Library and its card, pictures of $SCREEN in $DIR"
