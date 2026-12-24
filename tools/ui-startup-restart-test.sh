#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/StartupPreferences.cpp app/framework/StartupPreferences.hpp app/main.cpp
# check-all sources: app/view/ViewController.cpp app/MainWindow.cpp app/framework/Restart.cpp
# check-all sources: app/framework/InterfaceSize.cpp app/framework/UiSizes.cpp app/framework/ChromeStyle.cpp
# Restart for the preferences read only at a start (mitcad#3008, GitHub
# mitcad/Mitcad#998) in the Preferences dialog, on a saved design:
#   1. Interface size 200%, OK: one question, Restart MitCad; Later keeps it
#      saved for the next start.
#   2. Interface size back to this run's 100%, OK: no question.
#   3. The Browser background alone (applied at once), OK: no question.
#   4. Interface size 150%, Text size one step up and the Layout Docked in
#      one OK: one question for the three, not one each; Later.
#   5. Text size one more step up, OK: one question for all that waits
#      (the Interface size and the Layout kept with Later named again);
#      Restart Now: the window closes as a quit does and MitCad would start
#      again with the design (MITCAD_TEST_NO_RESTART=1 logs the command).
#   6. The next start applies the waiting settings: 150 %, Text size
#      110 %, the Docked layout by the preference; no question.
# Restart Now with unsaved changes (Cancel keeps MitCad open, nothing
# restarts) is tools/ui-chrome-layout-test.sh's, through the same question.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-startup-restart-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

WORK=$(mktemp -d /tmp/mitcad-ui-startup-restart.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
PLATE=$WORK/plate.mitcad
cat > "$WORK/plate.json" << 'JSON'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [-20, -20], "width": 40, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}
]
JSON
"$CLI" run "$WORK/plate.json" --save "$PLATE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
CONF=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
# The restart is logged, not started: the test starts the next run itself.
export MITCAD_TEST_NO_RESTART=1
# The layout is the preference's and the default's (Floating), not --chrome's.
export UI_DEFAULT_CHROME=1
# The Interface size alone scales the app at the next start.
unset QT_SCALE_FACTOR MITCAD_USER_QT_SCALE_FACTOR

# preferences_page [name]: Preferences on that page (Appearance if none),
# with the keyboard.
preferences_page() {
  local page=${1:-Appearance}
  ui_step "Preferences: $page (search)" ui_command "Preferences: $page"
  ui_expect_new "Preferences opened: $page, " "Preferences on its $page page"
  ui_focus_dialog '^Preferences$'
}

# asked_once text description: the question since the mark, once, with the
# words of its log line.
asked_once() {
  local count
  ui_expect_new "Startup restart: asked for $1" "$2"
  count=$(tail -n +$((${UI_MARK:-0} + 1)) "$UI_LOG" | grep -c '^Startup restart: asked for ')
  [ "$count" = 1 ] || ui_fail "$2: asked $count times"
  echo "ok   asked once"
}

# not_asked description: no question since the mark, and no Restart MitCad
# window, after the app has handled the OK.
not_asked() {
  ui_focus_main
  sleep 1
  ui_sync
  tail -n +$((${UI_MARK:-0} + 1)) "$UI_LOG" | grep -q '^Startup restart: asked' &&
    ui_fail "$1: a restart was asked"
  [ -n "$(xdotool search --onlyvisible --name '^Restart MitCad$' 2> /dev/null)" ] &&
    ui_fail "$1: a Restart MitCad window is open"
  echo "ok   $1: no question"
}

# expect_exit description: the app has ended on its own, normally.
expect_exit() {
  for _ in $(seq 1 50); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$1: MitCad did not exit"
  wait "$UI_RUNNER" || ui_fail "$1: abnormal exit"
  UI_RUNNER=""
  echo "ok   $1"
}

ui_start_display

echo "--- 1. Interface size 200%: one question, Later"
ui_start_app --no-native-dialogs --open "$PLATE"
ui_expect_log "Chrome: floating (the platform's default)" "Floating without a choice"
ui_mark
preferences_page
ui_step "Interface size (Alt+I, End: 200%)" ui_key alt+i End
ui_step "OK (Enter)" ui_key Return
ui_expect_new "Preferences: interface size 200% (at the next start)" "200% saved"
asked_once "interface size" "Restart MitCad asked for the Interface size"
ui_focus_dialog '^Restart MitCad$'
ui_step "later (Escape)" ui_key Escape
ui_focus_main
ui_expect_new "Startup restart: later (interface size at the next start)" "Later"
grep -q '^interfaceSize=200$' "$CONF" || ui_fail "200% is not saved"
echo "ok   200% kept for the next start"
ui_crashed && ui_fail "MitCad ended after Later"

echo "--- 2. Back to this run's 100%: no question"
ui_mark
preferences_page
ui_step "Interface size (Alt+I, Home: 100%)" ui_key alt+i Home
ui_step "OK (Enter)" ui_key Return
ui_expect_new "Preferences: interface size 100% (at the next start)" "100% saved"
not_asked "the Interface size back at this run's"

echo "--- 3. A setting applied at once alone: no question"
ui_mark
preferences_page "Browser and Timeline"
ui_expect_new "Preferences browser background at " "the Browser background on the Browser and Timeline page"
ui_step "Browser background (Alt+B, Home: Card)" ui_key alt+b Home
ui_step "OK (Enter)" ui_key Return
ui_expect_new "Preferences: browser background card" "the Card background saved"
not_asked "the Browser background alone"

echo "--- 4. Interface size, Text size and Layout in one OK: one question"
ui_mark
preferences_page
ui_step "Interface size (Alt+I, Home, Down, Down: 150%)" ui_key alt+i Home Down Down
ui_step "Text size (Alt+X, Right: 105%)" ui_key alt+x Right
ui_step "Layout (Alt+L, Home: Docked)" ui_key alt+l Home
ui_step "OK (Enter)" ui_key Return
ui_expect_new "Preferences: interface size 150% (at the next start)" "150% saved"
ui_expect_new "Preferences: text size 105% (at the next start)" "Text size 105% saved"
ui_expect_new "Layout preference: docked (restart asked)" "Docked saved"
asked_once "interface size, text size, layout" "one question for the three"
ui_focus_dialog '^Restart MitCad$'
ui_step "later (Escape)" ui_key Escape
ui_focus_main
ui_expect_new "Startup restart: later (interface size, text size, layout at the next start)" "Later for the three"
ui_expect_new "Layout restart: later (docked at the next start)" "the layout's own line"
sleep 1
ui_sync
[ -n "$(xdotool search --onlyvisible --name '^Restart MitCad$' 2> /dev/null)" ] &&
  ui_fail "a second Restart MitCad window after Later"
echo "ok   no second question"

echo "--- 5. Text size once more: one question for all that waits; Restart Now"
ui_mark
preferences_page
# Alt+X, as in 4 (Icon size's own is Alt+N since mitcad#3068).
ui_step "Text size (Alt+X, Right: 110%)" ui_key alt+x Right
ui_step "OK (Enter)" ui_key Return
ui_expect_new "Preferences: text size 110% (at the next start)" "Text size 110% saved"
asked_once "interface size, text size, layout" "one question for all three that wait"
ui_focus_dialog '^Restart MitCad$'
# Not through ui_step: MitCad quits to restart, which ui_step's check
# would take for a crash (as tools/ui-chrome-layout-test.sh does it).
ui_key Return
ui_expect_new "Startup restart: now" "Restart Now"
ui_expect_new "Restart: closing the window" "the window closes as a quit does"
ui_expect_new "Restart (test, not started): " "the restart's command" 20
COMMAND=$(sed -n 's/^Restart (test, not started): //p' "$UI_LOG" | tail -1)
case " $COMMAND " in
  *" --open $PLATE "*) ;;
  *) ui_fail "the restart does not open the saved design: $COMMAND" ;;
esac
echo "ok   the design again at the restart: $COMMAND"
expect_exit "MitCad quit to restart"

echo "--- 6. The next start: the waiting settings applied, no question"
ui_start_app --no-native-dialogs --open "$PLATE"
ui_expect_log "Interface size: 150% (" "Interface size 150% at the next start"
ui_expect_log "Text and icon size: Text size 110%, Icon size 100%" "Text size 110% at the next start"
ui_expect_log "Chrome: docked (the preference)" "Docked by the preference"
ui_mark
not_asked "the start"
ui_stop_app

ui_finish 'UI startup restart test'
