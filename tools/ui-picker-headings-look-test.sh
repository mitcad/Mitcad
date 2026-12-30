#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ChoiceHeading.cpp app/framework/ChoiceHeading.hpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/Theme.cpp app/framework/IconSizeStyle.cpp app/commands/SheetRulesChoices.cpp
# check-all sources: tools/ui-image-stats.py tools/ui-picker-headings-look.py
# check-all sources: tools/ui-scripts/picker-headings-look.mitcad-ui tools/ui-scripts/sheet-process.json
# The headings of a picker's open list (mitcad#7265) in the light and the
# dark theme: Face's Rules, whose list has the heading Built-in over the
# built-in rules (tools/ui-scripts/picker-headings-look.mitcad-ui). It saves
#   picker-headings-light.png  the open list, light
#   picker-headings-dark.png   the open list, dark
# in MITCAD_UI_LOG_DIR/ui-picker-headings-look when check-all gives a log
# folder, else in build/ui-picker-headings-look, overwritten by the next run,
# and measures in each that the heading is drawn at 4.5:1 or more, in the
# secondary text's colour (tools/ui-picker-headings-look.py). A look review
# takes the pictures from there: the heading is bold, quieter than the rows
# under it and easy to read. The other pickers' headings and the switch of
# the theme are app.unit's picker_heading_contrast.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-picker-headings-look-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
  pictures=$MITCAD_UI_LOG_DIR/ui-picker-headings-look
else
  # Work folder in the build tree, read after the run: a look review takes the
  # pictures from there.
  pictures=$root/build/ui-picker-headings-look
fi
mkdir -p "$pictures"
trap 'ui_cleanup' EXIT
ui_clear_design_locks "$pictures"

design=$pictures/sheet.mitcad
"$cli" run "$here/ui-scripts/sheet-process.json" --save "$design" > "$pictures/cli.log" 2>&1 \
  || { cat "$pictures/cli.log"; ui_fail "mitcad-cli: the design"; }
# My library: a folder that is not there, so that Built-in is the one heading.
export MITCAD_PRINT_LIBRARY_DIR=$pictures/no-library
export MITCAD_TEST_INPUT=$here/ui-scripts/picker-headings-look.mitcad-ui
ui_start_display
for theme in light dark; do
  echo "--- The $theme theme"
  picture=$pictures/picker-headings-$theme.png
  started=$pictures/started-$theme.stamp
  touch "$started"
  # Written afresh for each start (a repeated [appearance] group, mitcad#2196).
  mkdir -p "$UI_CONFIG/Mitcad"
  printf '[appearance]\ntheme=%s\nribbonLabels=icons\n\n' "$theme" > "$UI_CONFIG/Mitcad/Mitcad.conf"
  export MITCAD_TEST_PICTURE=$picture
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$design"
  for _ in $(seq 1 300); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "picker-headings-look: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log "Theme: $theme (preference" "the $theme theme is taken"
  ui_expect_log 'TestDriver: done' 'every step of the script'
  { [ -s "$picture" ] && [ ! "$picture" -ot "$started" ]; } || ui_fail "no picture $picture of this run"
  echo "ok   $picture"
  python3 "$here/ui-picker-headings-look.py" "$picture" "$theme" || ui_fail "the heading in $picture"
done
ui_finish "UI picker headings look"
