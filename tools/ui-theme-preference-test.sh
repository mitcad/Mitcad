#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/AppTheme.cpp app/framework/AppTheme.hpp app/framework/Theme.cpp app/framework/Theme.hpp
# check-all sources: app/main.cpp app/view/ViewController.cpp app/files/StartPage.cpp app/browser app/framework/GlassCard.cpp
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/theme-preference.mitcad-ui
# check-all sources: tools/ui-scripts/theme-first-frame.mitcad-ui
# Preferences › Display › Theme (mitcad#1330, GitHub mitcad/Mitcad#151)
# through the real UI, the shared input script
# tools/ui-scripts/theme-preference.mitcad-ui (also run by
# tools/ui-windows-theme-preference-test.ps1): on a light platform scheme,
# MitCad started with the setting appearance/theme=dark shows the Start
# page, the Browser's card, the Browser and the timeline dark; Light chosen
# in Preferences repaints them light without a restart, Dark dark again,
# and System follows the platform again (light, then its switch to dark
# and back). Each start checks the palette of the window's first paint
# ("Theme at the first frame: dark", mitcad#2922) before the settle wait.
# Three starts with the Start page, two without (below):
#   1. gtk3-floating: Qt's GTK platform theme (QT_QPA_PLATFORMTHEME=gtk3),
#      which honours the request, in the Floating layout.
#   2. gtk3-docked: the same in the Docked layout.
#   3. generic-floating: Qt's generic platform theme, which has no dark
#      scheme and keeps its palette: MitCad's own palette of the theme's
#      roles for Dark (at launch and when chosen again), none for Light and
#      System; the desktop's switch under System changes nothing there.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-theme-preference-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/theme-preference.mitcad-ui
export MITCAD_START_PAGE=1
CONF=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf

# run name theme desktop-dark layout: one start of MitCad on the platform
# theme with the Theme preference Dark stored; the app ends with the steps.
run() {
  export QT_QPA_PLATFORMTHEME=$2
  export MITCAD_TEST_THEME_DESKTOP_DARK=$3
  mkdir -p "$(dirname "$CONF")"
  # The Browser on its own card: the check measures its own background,
  # not the view's light gradient between Rows.
  printf '[appearance]\ntheme=dark\nbrowserBackground=card\n' > "$CONF"
  echo "--- $1"
  ui_start_app --ui=qt --no-mcp "--chrome=$4"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$1: the theme driver timed out"
  wait "$UI_RUNNER" ||
    ui_fail "$1: the theme driver failed: $(grep -E 'TestDriver|^Theme|^Start page (at launch|shown)' "$UI_LOG" | tail -14)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$1: dark at launch, light and dark from Preferences, System follows the platform"
  grep -E '^Theme: |^Preferences: theme |TestDriver: widget theme' "$UI_LOG" | sed 's/^/     /'
  grep -q '^theme=system$' "$CONF" || ui_fail "$1: System is not saved as appearance/theme"
  echo "ok   $1: saved as appearance/theme"
}

ui_start_display

run gtk3-floating gtk3 dark floating
run gtk3-docked gtk3 dark docked

run generic-floating generic light floating
own=$(grep -c "^Theme: dark (preference; MitCad's own palette, window #" "$UI_LOG")
[ "$own" -eq 2 ] || ui_fail "generic-floating: MitCad's own dark palette $own times, not 2 (at launch and chosen again)"
echo "ok   generic-floating: MitCad's own dark palette where the platform kept its light one"
grep -q '^Theme: light (preference)$' "$UI_LOG" ||
  ui_fail "generic-floating: Light did not take the platform's light palette"
echo "ok   generic-floating: Light on the platform's own palette"

# The document window without the Start page (mitcad#2922): dark from the
# first frame on, in the layout the runs above did not start without it.
#   4. generic-docked-document: Qt's generic platform theme, which keeps its
#      light palette: MitCad's own palette from the first frame, kept.
#   5. gtk3-floating-document: Qt's GTK platform theme, which answers the
#      request with an event once the loop runs: dark from the first frame,
#      the platform's own palette once it follows.
run_document() {
  export QT_QPA_PLATFORMTHEME=$2
  mkdir -p "$(dirname "$CONF")"
  printf '[appearance]\ntheme=dark\nbrowserBackground=card\n' > "$CONF"
  echo "--- $1"
  MITCAD_START_PAGE=0 MITCAD_TEST_INPUT=$here/ui-scripts/theme-first-frame.mitcad-ui \
    ui_start_app --ui=qt --no-mcp "--chrome=$3"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$1: the theme driver timed out"
  wait "$UI_RUNNER" ||
    ui_fail "$1: the theme driver failed: $(grep -E 'TestDriver|^Theme|^Start page (at launch|shown)' "$UI_LOG" | tail -14)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$1: the document window dark from its first frame on"
  grep -E '^Theme|TestDriver: widget theme' "$UI_LOG" | sed 's/^/     /'
}

run_document generic-docked-document generic docked
grep -q "^Theme: dark (preference; MitCad's own palette, window #" "$UI_LOG" ||
  ui_fail "generic-docked-document: MitCad's own dark palette did not stay where the platform kept its light one"
echo "ok   generic-docked-document: MitCad's own dark palette kept"

run_document gtk3-floating-document gtk3 floating

ui_finish 'UI theme preference test'
