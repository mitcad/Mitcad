#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/IconSizeStyle.cpp app/framework/IconSizeStyle.hpp app/framework/Theme.cpp
# check-all sources: app/framework/Theme.hpp app/framework/AppTheme.cpp app/framework/WindowStyle.cpp
# check-all sources: app/framework/TestDriverWidgets.cpp tools/ui-scripts/accent-highlight.mitcad-ui
# The accent whatever the platform's highlight is (mitcad#5565): with Qt's
# GTK platform theme (QT_QPA_PLATFORMTHEME=gtk3) and a GTK theme whose
# highlight is orange in its light scheme (Yaru, where it is installed;
# else GTK's own, whose blue is not the accent either), the application's
# palette and the palettes the GTK theme gives the menus, text fields, text
# boxes and lists have MitCad's accent as their Highlight, HighlightedText
# and Accent, and a menu's highlighted row is the accent's band with the
# control radius, inset 2 px, not the square band of the system's
# highlight (tools/ui-scripts/accent-highlight.mitcad-ui, the test driver's
# expect-accent-highlight). In the light and the dark scheme
# (MITCAD_TEST_COLOR_SCHEME), in the Floating and the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-accent-highlight-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
if [ -d /usr/share/themes/Yaru ]; then
  export GTK_THEME=Yaru
fi
ui_start_display
for scheme in light dark; do
  for chrome in floating docked; do
    ui_layout_pass "$chrome" || continue
    MITCAD_TEST_COLOR_SCHEME=$scheme MITCAD_TEST_INPUT=$here/ui-scripts/accent-highlight.mitcad-ui \
      ui_start_app --ui=qt --no-mcp --demo --chrome=$chrome
    for _ in $(seq 1 600); do
      kill -0 "$UI_RUNNER" 2> /dev/null || break
      sleep 0.2
    done
    kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the accent script ($scheme, $chrome) timed out"; exit 1; }
    wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
    UI_RUNNER=""
    ui_expect_log "Colour scheme in effect: $scheme " "the $scheme scheme in effect ($chrome)"
    ui_expect_log 'TestDriver: accent highlight: application ' "the palettes and a menu's row checked ($scheme, $chrome)"
    grep 'TestDriver: accent highlight: ' "$UI_LOG" | tail -1
    ui_expect_log 'TestDriver: done' "the accent in the palettes and the menu's band ($scheme, $chrome)"
  done
done
ui_finish 'The accent whatever the platform highlight is'
