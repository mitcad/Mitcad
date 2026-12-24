#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/PreferenceLinks.cpp app/framework/PreferenceLinks.hpp
# check-all sources: app/framework/PreferencesSearch.cpp app/framework/CommandPanel.cpp app/sketch/SketchPalette.cpp
# check-all sources: app/view/ViewController.cpp app/framework/SettingsWindow.cpp app/framework/TestDriver.cpp
# check-all sources: tools/cli tools/ui-scripts/preference-links.mitcad-ui
# check-all sources: tools/ui-scripts/preference-links-settings-open.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-profiles-on-open.json app/MainWindowPanelHelp.cpp
# A field's preference link (mitcad#3246, GitHub mitcad/Mitcad#857) in the
# Qt frontend on macOS, as tools/ui-preference-links-test.sh on Linux: the
# shared steps tools/ui-scripts/preference-links.mitcad-ui on the design of
# tools/ui-scripts/sketch-profiles-on-open.json, in the Settings window
# (Ctrl+W closes it): the cards' settings buttons open Extrude's page, Design
# at Default distance and the Selection card page (mitcad#5827,
# mitcad#6009); then
# tools/ui-scripts/preference-links-settings-open.mitcad-ui: with Settings
# already open on Appearance, the Sketch Palette's Show profiles button shows
# it on Sketch at Show profiles when a sketch opens.
# Usage: tools/ui-macos-preference-links-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-preference-links-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/links.mitcad
"$cli" run "$here/ui-scripts/sketch-profiles-on-open.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run sketch-profiles-on-open.json' >&2; exit 1; }
export MITCAD_TEST_PREFERENCES_TITLE='^Settings$'
export MITCAD_TEST_PREFERENCES_DONE=ctrl+w
MITCAD_TEST_INPUT=$here/ui-scripts/preference-links.mitcad-ui \
  ui_run_app preference-links --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$design"
ui_expect_log '^Preference page sketch opened$' \
  "the palette's settings button opens Preferences on Sketch"
ui_expect_log '^Preference link extrude_settings opened: extrude at preferencesExtrudeStart$' \
  "Extrude's settings button opens Extrude starts with"
ui_expect_log '^Preference link distance_settings opened: design at preferencesDefaultDistance$' \
  "Chamfer's settings button opens Default distance"
ui_expect_log '^Selection card title row: (.*, )?settings$' \
  "the Selection card's settings button at the right end of its heading row"
ui_expect_log '^Preference link selection_card_settings opened: selection_card at selectionCardFields$' \
  "the Selection card's settings button opens the Selection card page"
ui_expect_log '^TestDriver: focus ring: selectionCardSettings: ' \
  "Tab reaches the Selection card's settings button, which shows its focus ring"
ui_expect_log '^TestDriver: done' 'the settings shown, the sketch and the command kept their values'
ui_expect_no_log 'TestDriver: FAIL' 'no failed preference link assertion'
MITCAD_TEST_INPUT=$here/ui-scripts/preference-links-settings-open.mitcad-ui \
  ui_run_app preference-links-settings-open --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$design"
ui_expect_log '^Preferences setting shown: showProfilesOnOpen on Sketch$' \
  'Settings open on Appearance shows Show profiles when a sketch opens on Sketch'
ui_expect_log '^TestDriver: done' 'the sketch stayed open'
ui_expect_no_log 'TestDriver: FAIL' 'no failed preference link assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt preference links'
