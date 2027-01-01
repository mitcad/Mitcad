#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/ViewController.cpp app/view/PreferencesLightSources.cpp app/cloud/SyncPreferences.cpp
# check-all sources: app/framework/StartupPreferences.cpp app/framework/AppTheme.cpp app/framework/InterfaceSize.cpp
# check-all sources: app/framework/PreferencesPageLayout.hpp app/framework/TestDriverWindowFit.cpp
# check-all sources: app/framework/PreferencesRowLayout.cpp app/view/NavigationPreferences.hpp
# check-all sources: tools/ui-scripts/preferences-apply.mitcad-ui
# Preferences › Apply (mitcad#7750, MitCad Cloud feedback report 2681)
# through the real UI, the shared input script
# tools/ui-scripts/preferences-apply.mitcad-ui (also run by
# tools/ui-windows-preferences-apply-test.ps1): Apply saves every page as OK
# does and leaves the dialog open, Cancel then goes back to what was applied,
# and a setting read at a start asks to restart once, when Preferences has
# closed. On a 1366 x 768 screen at Text size 130 %, in the Floating and the
# Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-preferences-apply-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
UI_SCREEN_WIDTH=1366
UI_SCREEN_HEIGHT=768
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
# Qt's generic platform theme: Dark is MitCad's own palette.
export QT_QPA_PLATFORMTHEME=generic
export MITCAD_TEST_NO_RESTART=1
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/preferences-apply.mitcad-ui
CONF=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf

ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "--- the $layout layout"
  mkdir -p "$(dirname "$CONF")"
  # The Browser on its own card, whose background the theme's check reads.
  printf '[appearance]\ntheme=light\ntextSize=130\nbrowserBackground=card\n' > "$CONF"
  ui_start_app --ui=qt --no-mcp "--chrome=$layout"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$layout: the preferences apply driver timed out"
  wait "$UI_RUNNER" || { grep -n 'TestDriver' "$UI_LOG" | tail -20 >&2; ui_fail "$layout: the driver failed"; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: Apply saves all pages, Cancel keeps what was applied, one restart question"
done
ui_finish 'UI preferences apply'
