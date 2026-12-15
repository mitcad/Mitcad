#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/PlaneAndConstructionColors.cpp
# check-all sources: app/view/PlaneAndConstructionColors.hpp app/view/ViewController.cpp
# check-all sources: app/view/PreferencesRestore.cpp app/framework/Cursors.cpp app/sketch/SketchOverlay.cpp
# check-all sources: app/framework/SettingsWindow.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/plane-construction-colors.json
# check-all sources: tools/ui-scripts/plane-construction-colors.mitcad-ui
# check-all sources: tools/ui-scripts/plane-construction-colors-restore.mitcad-ui
# Plane color and Construction curve color (mitcad#4680, mitcad#4770) on
# macOS, where Preferences is the Settings window: the colours sit in its
# Display and Sketch panes, and a change is saved as it is made. The shared
# steps of tools/ui-plane-construction-colors-test.sh (Linux) on the design
# mitcad-cli makes (tools/ui-scripts/plane-construction-colors.json):
#   - the Floating layout on a fresh profile
#     (tools/ui-scripts/plane-construction-colors.mitcad-ui): the default
#     colours at the start; Plane color #505a64 and Construction curve
#     color #20a0a0 chosen in the Settings window, saved and drawn, outside
#     and in sketch mode;
#   - the Docked layout, MitCad started again on the same settings
#     (tools/ui-scripts/plane-construction-colors-restore.mitcad-ui): both
#     colours drawn at the start; Restore Defaults of Display and then of
#     Sketch give the default colours back, the construction lines' the
#     same as the first run's.
# The pictures of both reported cases are app.ui-macos-plane-construction-colors-look
# (tools/ui-macos-plane-construction-colors-look-test.sh).
# Usage: tools/ui-macos-plane-construction-colors-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo 'usage: ui-macos-plane-construction-colors-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/plane-construction-colors.mitcad
"$cli" run "$here/ui-scripts/plane-construction-colors.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run plane-construction-colors.json' >&2; exit 1; }
# The shared script. The color dialog's HTML field is focused by its name:
# macOS has no Alt mnemonics, so the label's Alt+H reaches no field there.
script=$UI_OUT/plane-construction-colors.mitcad-ui
awk '/^key alt\+h$/ { print "focus-widget qt_colorname_lineedit"; next } { print }' \
  "$here/ui-scripts/plane-construction-colors.mitcad-ui" > "$script" || exit 1
# Preferences is the Settings window here (no OK): Cmd+W closes it.
# --no-native-dialogs: the Qt color dialog with its HTML field, which the
# script types into (the system's color panel has none).
export MITCAD_TEST_PREFERENCES_DONE=ctrl+w

# The construction lines' colours the view logged in the last run.
construction_colors() {
  grep -oE 'free construction [0-9.]+ px in #[0-9a-f]{6}, dashed$' "$UI_LOG_FILE" | grep -oE '#[0-9a-f]{6}'
}

echo '=== First start, Floating'
MITCAD_TEST_INPUT=$script MITCAD_TEST_STEP_MS=100 \
  ui_run_app plane-construction-colors --ui=qt --chrome=floating --no-native-dialogs --no-recovery --no-mcp \
  --open "$design"
ui_expect_log '^Preferences: plane color #505a64$' 'floating: Plane color saved from the Settings window'
ui_expect_log '^Preferences: construction curve color #20a0a0$' \
  'floating: Construction curve color saved from the Settings window'
ui_expect_log '^TestDriver: done' 'floating: the planes and the construction lines drawn in the chosen colours'
ui_expect_no_log 'TestDriver: FAIL' 'floating: no failed step'
default_construction=$(construction_colors | head -n 1)
if [ -n "$default_construction" ] && [ "$default_construction" != '#20a0a0' ]; then
  ui_pass "floating: the construction lines in $default_construction by default"
else
  ui_fail "no default construction colour logged (got '$default_construction')"
fi

echo '=== Second start, Docked'
MITCAD_TEST_INPUT=$here/ui-scripts/plane-construction-colors-restore.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app plane-construction-colors-restore --ui=qt --chrome=docked --no-native-dialogs --no-recovery --no-mcp \
  --open "$design"
ui_expect_log '^Preferences: restore defaults, current group: display$' 'docked: Restore Defaults of the Display pane'
ui_expect_log '^Preferences: restore defaults, current group: sketch$' 'docked: Restore Defaults of the Sketch pane'
ui_expect_log '^TestDriver: done' 'docked: the choices kept after a restart, Restore Defaults gives the defaults back'
ui_expect_no_log 'TestDriver: FAIL' 'docked: no failed step'
restored=$(construction_colors | tail -n 1)
if [ -n "$default_construction" ] && [ "$restored" = "$default_construction" ]; then
  ui_pass "docked: the construction lines in $restored again after Restore Defaults"
else
  ui_fail "construction lines in '$restored' after Restore Defaults, not '$default_construction'"
fi
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: plane and construction curve colors on macOS; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: plane and construction curve colors on macOS; evidence in $UI_OUT"
