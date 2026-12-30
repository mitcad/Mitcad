#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/DocumentFrame.cpp app/DocumentFrame.hpp app/OpenDesignsPopup.cpp app/main.cpp
# check-all sources: app/framework/DesignSwitch.cpp app/framework/DesignSwitch.hpp app/files/MainWindowDesignSwitch.cpp
# check-all sources: app/WindowManager.cpp
# check-all sources: tools/cli tools/ui-scripts/design-switch-keys.mitcad-ui tools/ui-scripts/open-designs-list.json
# Next Design and Previous Design by real keys (mitcad#4515, GitHub
# mitcad/Mitcad#1557), xdotool on the test's own Xvfb display, with three
# designs in tabs of one window (tools/ui-scripts/design-switch-keys.mitcad-ui):
#   1. A new settings profile starts with Ctrl+Tab in recently used order.
#      Quick releases (Ctrl down, Tab down, Tab up, Ctrl up, and Ctrl up
#      before Tab up, at several timings within 50 ms) with the list held
#      back past Ctrl up: exactly one switch each, to the previous design,
#      and no list. Ctrl held: the list shows, Tab moves on, Shift let go
#      first keeps it, Ctrl let go shows the selected design.
#   2. Keys changed: Ctrl+Tab removed from Next Design and Alt+Q given, F8
#      for Previous Design: Ctrl+Tab does nothing, Alt+Q with Alt held opens
#      the list, Alt+Q again moves on, Alt let go shows the selection; F8
#      switches at once; Ctrl+W closes the shown design, and again the next
#      one shown (mitcad#4641); both keys kept after a restart.
#   3. A profile of an earlier version (settings without the choice) is
#      given tab order: Ctrl+Tab steps one tab on; kept after a restart.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-design-switch-keys-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-design-switch-keys.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/open-designs-list.json" --save "$work/Switch test A.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
cp "$work/Switch test A.mitcad" "$work/Switch test B.mitcad"
cp "$work/Switch test A.mitcad" "$work/Switch test C.mitcad"
export MITCAD_TEST_WORK=$work
# The switch's list only once a key is held 2 s: a quick release ends
# before it is drawn.
export MITCAD_TEST_DESIGN_SWITCH_LIST_MS=2000
conf=$UI_CONFIG/Mitcad/Mitcad.conf
# The profile is the test's: no settings of the test library's in it.
export UI_PANEL_TABS=1
ui_start_display

# start <what>: MitCad on A with B and C opened (C shown), the window
# focused for the keys.
start() {
  MITCAD_TEST_INPUT=$here/ui-scripts/design-switch-keys.mitcad-ui \
    ui_start_app --ui=qt --no-mcp --no-recovery --chrome=floating --open "$work/Switch test A.mitcad"
  for _ in $(seq 1 600); do
    grep -q '^TestDriver: \(done\|FAIL\)' "$UI_LOG" && break
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  grep -q '^TestDriver: done .*staying' "$UI_LOG" ||
    ui_fail "$1: the designs did not open: $(grep -m1 'TestDriver: FAIL' "$UI_LOG")"
  ui_focus_main
}

# since <regex>: the log's lines since the mark that match.
since() { tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -cE -- "$1" || true; }

# one_switch <what> <keys...>: the keys (one xdotool call), then exactly
# one switch since the mark, none of the list drawn.
one_switch() {
  local what=$1
  shift
  ui_mark
  xdotool "$@"
  ui_sync
  ui_wait_idle
  local switches lists
  switches=$(since '^Design switch (committed|at once): ')
  lists=$(since '^Design switch list shown$')
  [ "$switches" = 1 ] || ui_fail "$what: $switches switches, not 1"
  [ "$lists" = 0 ] || ui_fail "$what: the list was drawn"
  echo "ok   $what: $(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E '^Design switch (committed|at once): ' | tail -1)"
}

# closes_shown <shown> <next> <left>: Ctrl+W closes the shown design; only
# <left> have tabs then, in the tabs' order, and the window shows <next>.
# (Not read from "Recently shown designs:": it is logged when another design
# comes first in that order. B closed, the order is C, A; C closed, A is
# first already.)
closes_shown() {
  ui_mark
  xdotool key ctrl+w
  ui_expect_new "Document tabs shown: $3" "Ctrl+W closes the shown design, Switch test $1"
  ui_sync
  ui_wait_idle
  [ "$(since "^Document tabs shown: $3\$")" = 1 ] || ui_fail "Ctrl+W did not leave just $3 open"
  local title
  title=$(ui_window_title)
  [ "$title" = "Switch test $2.mitcad - MitCad" ] || ui_fail "after Ctrl+W the window shows '$title', not Switch test $2"
}

# 1. A new profile: recently used order.
start 'a new profile'
ui_expect_log 'Ctrl+Tab switches: new profile: recent' 'a new profile starts with recently used order'
grep -q '^designSwitchOrder=recent$' "$conf" || ui_fail 'the new profile did not keep recently used order'
one_switch 'Ctrl, Tab, Tab up, Ctrl up' keydown ctrl keydown Tab keyup Tab keyup ctrl
ui_expect_new "Design switch committed: 'Switch test B'" 'the quick release shows the previous design'
one_switch 'Ctrl up before Tab up' keydown ctrl keydown Tab keyup ctrl keyup Tab
ui_expect_new "Design switch committed: 'Switch test C'" 'and back'
one_switch 'both at once, released at once' keydown --delay 0 ctrl Tab keyup --delay 0 Tab ctrl
one_switch '5 ms apart, Ctrl up first' keydown --delay 5 ctrl Tab keyup --delay 5 ctrl Tab
one_switch '20 ms apart' keydown --delay 20 ctrl Tab keyup --delay 20 Tab ctrl
# Ctrl held: the list; Tab on; Shift let go first keeps it; Ctrl let go.
ui_mark
xdotool keydown ctrl key Tab
ui_expect_new 'Design switch started: ' 'Ctrl+Tab held starts a switch'
ui_expect_new 'Design switch list shown' 'the list shows while Ctrl is held'
xdotool keydown shift key Tab keyup shift
ui_expect_new 'Design switch selected: ' 'Ctrl+Shift+Tab moves the selection back'
ui_sync
[ "$(since '^Design switch (committed|canceled)')" = 0 ] || ui_fail 'Shift let go ended the switch'
xdotool key Tab
xdotool keyup ctrl
ui_expect_new 'Design switch committed: ' 'Ctrl let go shows the selected design'
ui_stop_app

# 2. Keys changed: Next Design Alt+Q (Ctrl+Tab removed), Previous Design F8.
printf '[documents]\ndesignSwitchOrder=recent\n\n[shortcuts]\nwindow.next_design=Alt+Q\nwindow.previous_design=F8\n' > "$conf"
start 'keys changed'
ui_mark
xdotool key ctrl+Tab
ui_sync
ui_wait_idle
[ "$(since '^(Design switch|Document tab stepped) ')" = 0 ] || ui_fail 'Ctrl+Tab switched with its key removed'
echo 'ok   Ctrl+Tab does nothing without its key'
ui_mark
xdotool keydown alt key q
ui_expect_new 'Design switch started: ' 'Alt+Q held starts a switch'
ui_expect_new 'Design switch list shown' 'the list shows while Alt is held'
xdotool key q
ui_expect_new 'Design switch selected: ' 'Alt+Q again moves on'
xdotool keyup alt
ui_expect_new 'Design switch committed: ' 'Alt let go shows the selection'
one_switch 'F8 switches at once' key F8
ui_expect_new "Design switch at once: 'Switch test B'" 'F8, a key without Ctrl or Alt, switches at once'
# Ctrl+W: B closed and C shown, then C closed and A shown.
closes_shown B C "'Switch test A' 'Switch test C'"
closes_shown C A "'Switch test A'"
ui_stop_app
grep -q '^window.next_design=Alt+Q$' "$conf" || ui_fail 'the assigned key was not kept'
start 'keys changed, restarted'
ui_expect_log 'Ctrl+Tab switches: kept recent' 'the choice is kept after a restart'
one_switch 'F8 after a restart' key F8
ui_stop_app

# 3. A profile of an earlier version: tab order.
printf '[documents]\nopenDesignsIn=tabs\n' > "$conf"
start 'an earlier profile'
ui_expect_log 'Ctrl+Tab switches: earlier profile: tabs' 'an earlier profile is given tab order'
grep -q '^designSwitchOrder=tabs$' "$conf" || ui_fail 'the earlier profile did not keep tab order'
ui_mark
xdotool key ctrl+Tab
ui_sync
ui_wait_idle
ui_expect_new "Document tab stepped to 'Switch test A'" 'Ctrl+Tab steps one tab on, wrapping, in tab order'
[ "$(since '^Design switch ')" = 0 ] || ui_fail 'tab order switched in recently used order'
ui_stop_app
start 'an earlier profile, restarted'
ui_expect_log 'Ctrl+Tab switches: kept tabs' 'tab order is kept after a restart'
ui_stop_app
ui_finish 'UI design switch by real keys and its preference'
