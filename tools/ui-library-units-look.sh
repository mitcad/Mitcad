#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The pictures of the search and the filters (mitcad#7929; Units mitcad#7713,
# Standards mitcad#7833) in Insert from Library and in the Build tab's
# component picker for their reviewer, not a recurring
# test (its name is not ui-*-test.sh, so no check picks it up): the parts
# library's metric and inch fasteners and tubes, on a screen of 1366 x 768,
# in the Floating and the Docked layout, light and dark (Qt's GTK platform
# theme, MITCAD_TEST_COLOR_SCHEME):
#   <dir>/<layout>-<theme>-rest.png     as the window opens in millimetres:
#                                       the chip Metric only, the inch ones
#                                       counted beside Show All
#   <dir>/<layout>-<theme>-all.png      after Show All: no chip
#   <dir>/<layout>-<theme>-chips.png    four chips: Metric only, Europe, a
#                                       supplier and a license
#   <dir>/<layout>-<theme>-filters.png  the panel of Filters open over them
#   <dir>/<layout>-<theme>-licenses.png its License list open
#   <dir>/<layout>-<theme>-size.png     M5x20 searched for: the best match
#                                       first
#   <dir>/<layout>-<theme>-corrected.png a misspelled word
#   The empty list, each with why and what helps:
#   <dir>/<layout>-<theme>-empty-hidden.png  only hidden ones found
#   <dir>/<layout>-<theme>-empty-group.png   nothing in the group shown
#   <dir>/<layout>-<theme>-empty-words.png   nothing by the words
#   <dir>/<layout>-<theme>-empty-cloud.png   MitCad Cloud not reached
#   <dir>/<layout>-<theme>-empty-library.png no library on this computer
#   <dir>/<layout>-<theme>-picker.png   Profile's picker, the inch tubes hidden
#   <dir>/<layout>-narrow.png           the window at its narrowest with four
#                                       chips
#   <dir>/<layout>-narrow-filters.png   there the panel open
#   <dir>/<layout>-narrow-all.png       there after Show All
# The app's logs as <dir>/<layout>-<theme>.log, <dir>/<layout>-<theme>-bare.log
# (no library, no MitCad Cloud) and <dir>/<layout>-narrow.log.
#
# What to look for: the search field as wide as the tiles with Filters and
# its number at the end; under it the chips, what is hidden, Show All and the
# tiles' size at the right end, on one line where the window has room, else
# wrapped with nothing cut; the tiles in the same place with and without
# chips; the panel under Filters, their right ends together, its labels and
# lists in two columns; an empty list's words and button in the middle of the
# tiles; the groups' numbers those of the tiles shown.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-library-units-look.sh <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
DIR=${1:?usage: tools/ui-library-units-look.sh <dir>}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)
export UI_SCREEN_WIDTH=1366 UI_SCREEN_HEIGHT=768
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
export MITCAD_LIBRARIES_DIR=$DIR/cache

if [ ! -d "$DIR/parts/.git" ]; then
  mkdir -p "$DIR/supplier"
  python3 "$here/libraries/make-profile-library.py" --cli "$CLI" --source "$DIR/supplier" --out "$DIR/parts" \
    --only hss-square-a500,shs-en10219 --work "$DIR" --version 0.9.0 --no-render > "$DIR/generator.log" 2>&1 ||
    { cat "$DIR/generator.log"; ui_fail "the tubes' generator failed"; }
  python3 "$here/libraries/make-fastener-library.py" --cli "$CLI" --out "$DIR/parts" --sizes M6,1/4 --merge \
    --version 1.0.0 --no-render --commit >> "$DIR/generator.log" 2>&1 ||
    { cat "$DIR/generator.log"; ui_fail "the fasteners' generator failed"; }
fi
"$CLI" library fetch "$DIR/parts" > "$DIR/fetch.log" 2>&1 || { cat "$DIR/fetch.log"; ui_fail "the library fetch failed"; }

# shot name: the whole screen, the mouse away (no hover, no tooltip).
shot() {
  xdotool mousemove 5000 5000
  ui_wait_idle
  ui_sync
  sleep 2
  xwd -root -silent > "$DIR/screen.xwd"
  python3 "$here/xwd2png.py" "$DIR/screen.xwd" "$DIR/$variant-$1.png"
  echo "ok   $DIR/$variant-$1.png"
}

# The filters' choices, the group and the window's size left out of the
# settings.
forget() {
  [ -f "$UI_CONFIG/Mitcad/Mitcad.conf" ] &&
    sed -i '/^units=/d; /^standards=/d; /^supplierFilter=/d; /^size=@Size/d; /^view0.group=/d; /^view0.component=/d' \
      "$UI_CONFIG/Mitcad/Mitcad.conf"
  return 0
}
# browser: Insert from Library opened.
browser() {
  ui_mark
  ui_step "Insert from Library (command search)" ui_command "Insert from Library"
  ui_focus_dialog '^Insert from Library$'
}
# search TEXT: it in place of the search before.
search() {
  local text=$1
  ui_mark
  ui_step "search $text"                      eval 'ui_key alt+s ctrl+a; ui_sync; xdotool type --delay 40 "$text"'
  ui_expect_new "Library search '$text': " "searched"
}
# show_all: every filter off, with the panel closed.
show_all() {
  ui_mark
  ui_step "Show All (Alt+H)"                  ui_key alt+h
  ui_expect_new "Part picker filters: none; 0 hidden" "no filter in use"
}
# choose_four: Metric only is there; Europe, the first supplier and the first
# license in the panel, which stays open.
choose_four() {
  ui_mark
  ui_step "Standards (Alt+A), Europe (Home)"  eval 'ui_key alt+a; ui_sync; ui_key Home'
  ui_expect_new "Part picker standards europe hide " "Europe"
  ui_mark
  ui_step "Supplier (Alt+R), the first (Home, Down)" eval 'ui_key alt+r; ui_sync; ui_key Home Down'
  ui_expect_new "Part picker supplier " "a supplier"
  ui_mark
  ui_step "License (Alt+L), the first (Down)" eval 'ui_key alt+l; ui_sync; ui_key Down'
  ui_expect_new "Library browser license: CC0-1.0" "a license"
}

ui_start_display
for layout in floating docked; do
  for theme in light dark; do
    variant=$layout-$theme
    echo "--- $variant"
    # The choices of the run before are forgotten: the window opens by the
    # millimetres of new designs, with every region (ui-test-lib.sh).
    forget
    MITCAD_TEST_COLOR_SCHEME=$theme ui_start_app --no-native-dialogs --chrome=$layout
    browser
    ui_expect_new "Part picker filters: Metric only; " "Metric only by the millimetres"
    shot rest
    choose_four
    shot filters
    ui_step "the list (Alt+Down)"             ui_key alt+Down
    shot licenses
    ui_step "close the list, the panel"       eval 'ui_key Escape; ui_sync; ui_key Escape'
    shot chips
    show_all
    shot all
    search "M5x20"
    shot size
    search "scew"
    ui_expect_new "Part picker search read as 'screw'" "the nearest word"
    shot corrected
    search "qqqqqq"
    ui_expect_new "Library browser empty: nothing found" "nothing by the words"
    shot empty-words
    ui_mark
    ui_step "no search (Alt+S, Delete)"       ui_key alt+s ctrl+a Delete
    ui_expect_new "Library search '': " "everything again"
    ui_mark
    ui_step "the group General fasteners (Alt+O, Gen)" eval 'ui_key alt+o; ui_sync; ui_type_ahead "Gen"'
    ui_expect_new "Part picker group General fasteners: " "the group"
    search "10219"
    ui_expect_new "Library browser empty: nothing in General fasteners, " "the tubes are elsewhere"
    shot empty-group
    ui_mark
    ui_step "all components (Alt+O, All)"     eval 'ui_key alt+o; ui_sync; ui_type_ahead "All"'
    ui_expect_new "Part picker group All components: " "all of them"
    ui_mark
    ui_step "Metric only (Alt+N, Down), close" eval 'ui_key alt+n; ui_sync; ui_key Down; ui_sync; ui_key Escape'
    search "ASME"
    ui_expect_new "Library browser empty: " "nothing but hidden ones found"
    shot empty-hidden
    ui_step "close (Escape)"                  ui_key Escape
    ui_focus_main
    ui_mark
    ui_step "Profile (command search)"        ui_command "Profile"
    ui_expect_new "Command Profile started" "Profile"
    ui_step "the picker (the Component tile)" ui_click_logged "Panel Profile input part"
    ui_expect_new "Part picker opened: " "the picker"
    shot picker
    cp -f "$UI_LOG" "$DIR/$variant.log"
    ui_crashed && ui_fail "the application crashed"
    ui_stop_app
    # No library on this computer, and a MitCad Cloud that does not answer.
    forget
    MITCAD_LIBRARIES_DIR=$DIR/none MITCAD_TEST_COLOR_SCHEME=$theme \
      MITCAD_CLOUD_AVAILABLE=1 MITCAD_CLOUD_SERVICE=http://127.0.0.1:9 MITCAD_TEST_KEYCHAIN=off \
      ui_start_app --no-native-dialogs --chrome=$layout
    browser
    ui_expect_new "Library browser empty: nothing fetched yet, press Update" "no library" 20
    shot empty-library
    ui_mark
    ui_step "Source (Alt+F, Alt+O), Community (End), close" \
      eval 'ui_key alt+f; ui_sync; ui_key alt+o; ui_sync; ui_key End; ui_sync; ui_key Escape'
    ui_expect_new "Library browser empty: the Community components were not read" "not reached" 20
    shot empty-cloud
    cp -f "$UI_LOG" "$DIR/$variant-bare.log"
    ui_crashed && ui_fail "the application crashed"
    ui_stop_app
  done
  # The narrowest window: a kept size below what it takes opens at that.
  variant=$layout
  echo "--- $layout, the narrowest window"
  forget
  printf '\n[libraryBrowser]\nsize=@Size(200 600)\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
  MITCAD_TEST_COLOR_SCHEME=light ui_start_app --no-native-dialogs --chrome=$layout
  browser
  choose_four
  shot narrow-filters
  ui_step "close the panel (Escape)"          ui_key Escape
  shot narrow
  show_all
  shot narrow-all
  cp -f "$UI_LOG" "$DIR/$layout-narrow.log"
  ui_crashed && ui_fail "the application crashed"
  ui_stop_app
done
ui_finish "the search and the filters of Insert from Library, pictures in $DIR"
