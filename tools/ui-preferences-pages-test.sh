#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/PreferencePages.cpp app/view/PreferencePages.hpp app/view/ViewController.cpp
# check-all sources: app/view/PreferencesRestore.cpp app/framework/PreferencesPageList.hpp
# check-all sources: app/framework/PreferencesSearch.cpp app/framework/SettingsWindow.cpp
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/preferences-pages.mitcad-ui
# Preferences' pages under their groups (mitcad#5812) through the real UI,
# the shared input script tools/ui-scripts/preferences-pages.mitcad-ui (also
# run by tools/ui-windows-preferences-pages-test.ps1 and
# tools/ui-macos-preferences-pages-test.sh) on a new design, in the Floating
# and the Docked layout, in the light theme: the old page id `display`
# opens Appearance under the Look heading, every row of the forms has its
# place, the search finds "anaglyph", "calibrate", "autosave", "slicer" and
# "dark" on the pages that hold those settings now, Extrude's card and the
# selection card have pages of their own, and the settings split off
# Display's rows are on 3D View, Sketch and Design. (Pictures of the pages
# for a look review: tools/ui-preferences-pages-look.sh.)
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-preferences-pages-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/preferences-pages.mitcad-ui
# Closes Preferences (Cancel: nothing changed).
export MITCAD_TEST_PREFERENCES_DONE=Escape
ui_start_display
for chrome in floating docked; do
  ui_layout_part "$chrome" || continue
  echo "--- the $chrome layout"
  mkdir -p "$UI_CONFIG/Mitcad"
  # The theme written afresh, as in ui-half-way-highlight-test.sh.
  printf '[appearance]\ntheme=light\n\n' > "$UI_CONFIG/Mitcad/Mitcad.conf"
  ui_start_app --ui=qt --no-mcp --chrome=$chrome
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "preferences pages driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'Preferences opened: Appearance, ' "the old page id opens Appearance ($chrome)"
  ui_expect_log 'Preferences search: "autosave": 1 matches on Files and Saving' "autosave on Files and Saving ($chrome)"
  ui_expect_log 'Preferences opened: Extrude, ' "Extrude's card has its page ($chrome)"
  # Anchored: the driver's trace of the script's own expect-no-log line names
  # the same words.
  if grep -Eq '^Preferences row not placed' "$UI_LOG"; then
    ui_fail "a row has no place ($chrome): $(grep -Em1 '^Preferences row not placed' "$UI_LOG")"
  else
    echo "ok   every row has its place ($chrome)"
  fi
  ui_expect_log 'TestDriver: done' "pages, headings, search and the split rows as expected ($chrome)"
done
ui_finish 'UI preferences pages'
