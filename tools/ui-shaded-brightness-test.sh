#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/ShadedBrightnessPreference.cpp app/view/ShadedBrightnessPreference.hpp
# check-all sources: app/view/ViewController.cpp app/view/ViewController.hpp app/view/PreferencesRestore.cpp
# check-all sources: app/view/PreferencesTransfer.cpp app/framework/SettingsTransfer.cpp
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/framework/AppTheme.cpp app/framework/Theme.cpp tools/cli
# check-all sources: tools/ui-scripts/shaded-brightness.mitcad-ui tools/ui-scripts/shaded-brightness-restart.mitcad-ui
# check-all sources: tools/ui-scripts/shaded-brightness.json
# Preferences › Appearance › Brightness in Dark (mitcad#3285, GitHub
# mitcad/Mitcad#1114) through the real UI, on a design that mitcad-cli
# makes (tools/ui-scripts/shaded-brightness.json: one box in the default
# appearance). MitCad started with the setting appearance/theme=dark and no
# brightness saved. First start, Floating
# (tools/ui-scripts/shaded-brightness.mitcad-ui): lit at 75 % by default,
# its faces told apart; 100 % relights the open view at once and is saved
# with OK, the top face brighter than at 75 %; a change cancelled puts the
# saved level back; 60 % saved; Light lights at 100 % with 60 % kept, Dark
# relights at 60 %. Second start, Docked, the same settings
# (shaded-brightness-restart.mitcad-ui): 60 % kept, Restore Defaults of the
# Appearance group saves 75 % and the Theme System (light here, the standard
# lighting), and Dark then lights at the restored 75 %.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-shaded-brightness-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design in build/ui-shaded-brightness/ (overwritten by the next run).
work=$root/build/ui-shaded-brightness
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/shaded-brightness.json" --save "$work/box.mitcad" || exit 1
CONF=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
ui_start_display

mkdir -p "$(dirname "$CONF")"
# The Theme Dark; no view/darkShadedBrightness: the default, 75 %.
printf '[appearance]\ntheme=dark\n' > "$CONF"

# run <script> <layout>: the script's start, to its end.
run() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --chrome="$2" --open "$work/box.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "shaded brightness driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver\|View shaded brightness\|^Theme: " "$UI_LOG" | tail -30 >&2; exit 1; }
  UI_RUNNER=""
}

echo "=== First start, Floating, the Theme Dark"
run shaded-brightness floating
ui_expect_log 'View shaded brightness: 75%' 'the dark theme lit at 75 % by default'
ui_expect_log 'Preferences: brightness in dark 100%' '100 % saved'
ui_expect_log 'View shaded brightness: 100%' 'the open view relit at 100 %'
ui_expect_log 'Preferences: brightness in dark 60%' '60 % saved'
ui_expect_log 'View shaded brightness: 60%' 'the open view relit at 60 %'
ui_expect_log 'TestDriver: done' 'Light lit at 100 %, Dark again at the saved 60 %'

echo "=== Second start, Docked"
run shaded-brightness-restart docked
ui_expect_log 'View shaded brightness: 60%' 'the kept 60 % lit after the restart'
ui_expect_log 'Preferences: restore defaults, current group: appearance' 'Restore Defaults of the Appearance page'
ui_expect_log 'View shaded brightness: 75%' 'the defaults restored: Dark lit at 75 %'
ui_expect_log 'TestDriver: done' 'kept across the restart, the default restored'
ui_finish 'UI shaded brightness'
