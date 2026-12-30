#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/framework/Command.cpp app/framework/Command.hpp
# check-all sources: app/framework/ChoiceDropDowns.cpp app/view/PreferencePages.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPanel.hpp app/view/ViewController.cpp
# check-all sources: tools/ui-scripts/extrude-drop-downs.mitcad-ui tools/ui-scripts/extrude-drop-downs-edit.mitcad-ui
# check-all sources: tools/ui-scripts/extrude-icon-rows.json
# check-all sources: tools/ui-scripts/extrude-drop-downs-look.mitcad-ui
# check-all sources: app/framework/AppTheme.cpp app/framework/Theme.cpp app/framework/UiSizes.hpp
# Preferences › Design › Use drop-down lists for command options
# (mitcad#5705, GitHub mitcad/Mitcad#1787) through the real UI, in the
# Docked and the Floating layout, on the block with a free rectangle beside
# it of tools/ui-scripts/extrude-icon-rows.json:
#   - off by default (the first layout starts without the setting; the icon
#     buttons then: tools/ui-extrude-icon-rows-test.sh);
#   - switched on in Preferences › Design: a new Extrude's Start,
#     Direction, Extent and Extent 2 are drop-downs named by their labels,
#     chosen by the keyboard (Tab, the arrow keys) and the mouse, with
#     their dependent rows (the To Object picks) and Start's options for a
#     sketch profile and a body face; OK makes the body, the design saved
#     (tools/ui-scripts/extrude-drop-downs.mitcad-ui);
#   - after a restart still on: the edit shows the saved choices in
#     drop-downs and OK changes the body; switched off, the next edit shows
#     them as icon buttons and OK makes the same body as the drop-downs did
#     (tools/ui-scripts/extrude-drop-downs-edit.mitcad-ui);
#   - in the narrow panel (the 300 px Docked panel and Floating card) of the
#     first run, in the light theme, and in a third start with the dark
#     theme at Text size and Icon size 200 % in the panel's or card's least
#     width (mitcad#5716): each drop-down shows its option whole, apart from
#     its label and the next rows, in their order, its text readable in the
#     theme's text color, and the panel no wider for the drop-downs
#     (tools/ui-scripts/extrude-drop-downs-look.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-extrude-drop-downs-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-extrude-drop-downs.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_LOG_PICKS=1

ui_start_display

# run <script> <design> <layout> <what>: the app on the design with the
# input script, until the script ends.
run() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1
  ui_start_app --ui=qt --no-mcp --open "$2" --chrome="$3"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$4: the driver timed out ($3)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log "Chrome: $3 (--chrome" "the $3 layout"
  ui_expect_log 'TestDriver: done' "$4 ($3)"
}

for layout in docked floating; do
  ui_layout_pass "$layout" || continue
  echo "--- The $layout layout"
  design=$work/$layout.mitcad
  "$cli" run "$here/ui-scripts/extrude-icon-rows.json" --save "$design" > "$work/cli.log" 2>&1 ||
    { cat "$work/cli.log"; ui_fail 'mitcad-cli: the block'; }
  run extrude-drop-downs.mitcad-ui "$design" "$layout" "switched on, a new Extrude's drop-downs"
  ui_expect_log 'Preferences: drop-down lists for command options on' 'the preference switched on'
  ui_expect_log 'Panel Extrude Tab: start -> direction' 'Tab from Start to Direction'
  ui_expect_log 'Extrude: Start set back to Profile Plane' 'a body face sets Start back'
  # The app started again on the saved design: the setting kept.
  run extrude-drop-downs-edit.mitcad-ui "$design" "$layout" "after a restart, the edits"
  ui_expect_log 'Preferences: drop-down lists for command options off' 'the preference switched off'
done

# expect_narrow <layout>: Extrude's panel never wider than its page, and the
# Docked panel at its least width each time it was laid out (Box's and
# Extrude's), or the Floating Command card as wide for Extrude as for Box:
# the drop-downs do not make the narrow panel wider (mitcad#5716).
expect_narrow() {
  local width page least widths
  grep -q '^Panel Extrude width ' "$UI_LOG" || ui_fail "$1: Extrude's panel width is not logged"
  while read -r width page; do
    [ "$width" -le "$page" ] || ui_fail "$1: Extrude's panel is $width px wide in its $page px page"
  done < <(sed -n 's/^Panel Extrude width \([0-9]*\) of \([0-9]*\)$/\1 \2/p' "$UI_LOG")
  if [ "$1" = docked ]; then
    grep -qE '^Command panel width [0-9]+ \(at least [0-9]+\)$' "$UI_LOG" ||
      ui_fail "$1: the Command panel's width is not logged"
    while read -r width least; do
      [ "$width" -eq "$least" ] || ui_fail "$1: the Command panel is $width px wide, wider than its least $least px"
    done < <(sed -n 's/^Command panel width \([0-9]*\) (at least \([0-9]*\))$/\1 \2/p' "$UI_LOG")
    least=$(sed -n 's/^Command panel width [0-9]* (at least \([0-9]*\))$/\1/p' "$UI_LOG" | tail -1)
    echo "ok   $1: the Command panel at its least width ($least px) for Box and Extrude"
  else
    widths=$(sed -n 's/^Floating cards: .*; commandDock\( (over the view)\)\{0,1\} [0-9]*,[0-9]* \([0-9]*\)x.*/\2/p' "$UI_LOG" |
      sort -un)
    [ -n "$widths" ] || ui_fail "$1: the Command card's width is not logged"
    [ "$(wc -l <<< "$widths")" -eq 1 ] ||
      ui_fail "$1: the Command card changed its width: $(tr '\n' ' ' <<< "$widths")"
    echo "ok   $1: the Command card $widths px wide for Box and Extrude"
  fi
  grep -E '^Panel Extrude inputs|^TestDriver: choice readable: ' "$UI_LOG" | tail -6 | sed 's/^/     /'
}

# The third run (mitcad#5716): the preference on in the dark theme (MitCad's
# own dark palette on Qt's generic platform theme, as
# tools/ui-theme-preference-test.sh starts it), at Text size and Icon size
# 200 % (as tools/ui-docked-command-width-test.sh starts it) and the narrow
# panel (no width remembered: the Docked panel and the Floating card at
# their least width), on a new block
# (tools/ui-scripts/extrude-drop-downs-look.mitcad-ui).
unset QT_SCALE_FACTOR MITCAD_USER_QT_SCALE_FACTOR GTK_THEME MITCAD_TEST_COLOR_SCHEME
export QT_QPA_PLATFORMTHEME=generic
conf=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
for layout in docked floating; do
  ui_layout_pass "$layout" || continue
  echo "--- The $layout layout: dark, text and icons 200%, the narrow panel"
  export MITCAD_TEST_LAYOUT=$layout
  design=$work/look-$layout.mitcad
  "$cli" run "$here/ui-scripts/extrude-icon-rows.json" --save "$design" > "$work/cli.log" 2>&1 ||
    { cat "$work/cli.log"; ui_fail 'mitcad-cli: the block'; }
  mkdir -p "$(dirname "$conf")"
  printf '[appearance]\ntheme=dark\ntextSize=200\niconSize=200\n\n[panels]\nextrudeDropDowns=true\n' > "$conf"
  run extrude-drop-downs-look.mitcad-ui "$design" "$layout" "dark, text and icons 200%, the narrow panel"
  ui_expect_log "Theme: dark (preference; MitCad's own palette" 'the dark theme'
  expect_narrow "$layout"
done

ui_finish "UI Extrude's options as drop-down lists by the preference"
