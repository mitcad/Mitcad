#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/PreferencePages.cpp app/view/ViewController.cpp app/framework/SettingsWindow.cpp
# check-all sources: app/framework/PreferencesPageList.hpp app/framework/PreferencesSearch.cpp
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/preferences-pages.mitcad-ui
# Preferences' pages under their groups (mitcad#5812) in the Settings window
# of the Qt frontend: the shared input script
# tools/ui-scripts/preferences-pages.mitcad-ui of
# tools/ui-preferences-pages-test.sh on a new design. The old page id
# `display` opens Appearance under the Look heading of the page list, every
# row of the forms has its place, the search finds "anaglyph", "calibrate",
# "autosave", "slicer" and "dark" on the panes that hold those settings now,
# Extrude's card and the selection card have panes of their own, and the
# settings split off Display's rows are on 3D View, Sketch and Design.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo 'usage: ui-macos-preferences-pages-test.sh <app> <output>' >&2
  exit 2
fi
ui_init "$1" "$2"
UI_TIMEOUT=300
# Closes the Settings window, as in ui-macos-preferences-search-test.sh.
export MITCAD_TEST_PREFERENCES_DONE=ctrl+w
MITCAD_TEST_INPUT=$here/ui-scripts/preferences-pages.mitcad-ui \
  ui_run_app preferences-pages --ui=qt --no-native-dialogs --no-recovery --no-mcp
ui_expect_log 'Preferences search: "autosave": 1 matches on Files and Saving' 'autosave on Files and Saving'
ui_expect_log '^TestDriver: done' 'pages, headings, search and the split rows as expected'
# Anchored: the driver's trace of the script's own expect-no-log line names
# the same words.
if grep -Eq '^Preferences row not placed' "$UI_LOG_FILE"; then
  ui_fail "every row has its place: $(grep -Em1 '^Preferences row not placed' "$UI_LOG_FILE")"
else
  ui_pass 'every row has its place'
fi
ui_expect_no_log 'TestDriver: FAIL' 'no failed assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt preferences pages'
