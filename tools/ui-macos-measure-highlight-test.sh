#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ResultRows.cpp app/framework/ResultRows.hpp app/framework/CommandSession.cpp
# check-all sources: app/view/MeasureReadoutOverlay.cpp app/commands/InspectCommands.cpp app/framework/AppTheme.cpp
# check-all sources: tools/ui-scripts/measure-highlight.mitcad-ui tools/ui-scripts/measure-highlight.json tools/cli
# Measure's highlighted result row on the shared Qt panel (mitcad#4780, the
# follow-up of mitcad#4674): the input script
# tools/ui-scripts/measure-highlight.mitcad-ui on the two boxes mitcad-cli
# makes of tools/ui-scripts/measure-highlight.json, started light (the
# theme System, MITCAD_TEST_COLOR_SCHEME=light), in four runs:
#   floating         the Floating layout at its default width;
#   docked-wide      the Docked layout, the Command dock 600 px wide
#                    (commandPanel/dockWidth);
#   floating-narrow  the Floating layout at a system text size of 175 %
#   docked-narrow    and the Docked one, the panel at its minimum width:
#                    the values that do not fit beside their names go under
#                    them.
# Each run: a straight edge's Length lit from its callout in the view
# (light, then dark with the row lit), then a pair's distance, Δx and the
# second pick's Length (dark, then light with Δx lit). Here, from the
# logged "highlight:" lines: the light surface's Text dark and the dark
# surface's light, the two fills apart; the result rows whole, on one line
# each with one decimal axis in the wide panel. The pictures are in
# <output>/shots (measure-highlight-<run>-*.png), the panel's alone in
# *-panel.png, for a person to look at.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-measure-highlight-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
work=$UI_OUT/files
shots=$UI_OUT/shots
mkdir -p "$work" "$shots" "$MITCAD_SETTINGS_DIR/nocodo.fi"
rm -f "$shots"/measure-highlight-*.png
"$cli" run "$here/ui-scripts/measure-highlight.json" --save "$work/boxes.mitcad" || exit 1

# luma #aarrggbb: the color's brightness, 0 to 255.
luma() {
  local c=${1#\#}
  awk -v r=$((16#${c:2:2})) -v g=$((16#${c:4:2})) -v b=$((16#${c:6:2})) 'BEGIN { printf "%d", 0.299 * r + 0.587 * g + 0.114 * b }'
}

# highlight_part run key surface field: field 1 (HoverFill) or 2 (Text) of
# the last "highlight:" line of the row on that surface.
highlight_part() {
  grep -E "^Panel Measure result $2 highlight: .* of the $3 surface; " "$UI_LOG_FILE" | tail -n 1 |
    sed -nE "s/.* highlight: HoverFill (#[0-9a-f]{8}), Text (#[0-9a-f]{8}) of the .*/\\$4/p"
}

# check_theme run key: the row's Text dark on the light surface and light on
# the dark one, its fills apart.
check_theme() {
  local light_fill light_text dark_fill dark_text
  light_fill=$(highlight_part "$1" "$2" light 1)
  light_text=$(highlight_part "$1" "$2" light 2)
  dark_fill=$(highlight_part "$1" "$2" dark 1)
  dark_text=$(highlight_part "$1" "$2" dark 2)
  if [ -z "$light_text" ] || [ -z "$dark_text" ]; then
    ui_fail "$1: $2 not painted on both surfaces (light '${light_text:-none}', dark '${dark_text:-none}')"
    return
  fi
  if [ "$(luma "$light_text")" -lt 128 ] && [ "$(luma "$dark_text")" -ge 128 ] && [ "$light_fill" != "$dark_fill" ]; then
    ui_pass "$1: $2 in Text $light_text on HoverFill $light_fill (light), $dark_text on $dark_fill (dark)"
  else
    ui_fail "$1: $2's pair does not follow the theme: light Text $light_text on $light_fill, dark Text $dark_text on $dark_fill"
  fi
}

for spec in floating:floating:wide docked-wide:docked:wide floating-narrow:floating:narrow docked-narrow:docked:narrow; do
  IFS=: read -r name chrome size <<< "$spec"
  echo "--- $name"
  if [ "$name" = docked-wide ]; then
    printf '[commandPanel]\ndockWidth=600\n' > "$MITCAD_SETTINGS_DIR/nocodo.fi/Mitcad.ini"
  else
    : > "$MITCAD_SETTINGS_DIR/nocodo.fi/Mitcad.ini"
  fi
  if [ "$size" = narrow ]; then
    export MITCAD_TEST_SYSTEM_TEXT_SIZE=175
  else
    unset MITCAD_TEST_SYSTEM_TEXT_SIZE
  fi
  MITCAD_TEST_LAYOUT=$name MITCAD_TEST_WORK=$shots MITCAD_TEST_COLOR_SCHEME=light \
    MITCAD_TEST_INPUT=$here/ui-scripts/measure-highlight.mitcad-ui MITCAD_TEST_STEP_MS=100 \
    ui_run_app "measure-highlight-$name" --ui=qt --no-recovery --no-mcp "--chrome=$chrome" --open "$work/boxes.mitcad"
  ui_expect_log '^TestDriver: done' "$name: each row lit from the view in its theme's HoverFill and Text, light and dark"
  ui_expect_no_log 'TestDriver: FAIL' "$name: no failed highlight assertion"
  check_theme "$name" '1 Length'
  check_theme "$name" 'Δx'
  # The pair's rows: none cut (a group's header may be shortened at its
  # end), in the wide panel each on one line, the numbers on one axis.
  fit=$(grep -E '^Panel Measure result: [0-9]+ rows, ' "$UI_LOG_FILE" | tail -n 1)
  width=$(grep -oE '^Panel Measure width [0-9]+ of' "$UI_LOG_FILE" | tail -n 1 | tr -dc '0-9')
  if [ -z "$fit" ]; then
    ui_fail "$name: the result rows' fit is not logged"
  elif [[ $fit =~ cut:\ (.*) ]] && [[ ${BASH_REMATCH[1]} =~ (^|,\ )[^g] ]]; then
    ui_fail "$name: a result row is cut at ${width:-?} px: $fit"
  elif [ "$size" = wide ]; then
    axis=$(grep -E '^Panel Measure result decimal axis x ' "$UI_LOG_FILE" | tail -n 1)
    if [[ $fit == *'rows, one line each' ]] &&
        [[ $axis =~ ^Panel\ Measure\ result\ decimal\ axis\ x\ [0-9]+,\ units\ x\ [0-9]+:\ Minimum\ distance,\ .*2\ Length ]]; then
      ui_pass "$name: at ${width:-?} px every row on one line, one decimal axis (${axis#*axis })"
    else
      ui_fail "$name: at ${width:-?} px the rows are not on one line and one axis: $fit; ${axis:-no axis logged}"
    fi
  else
    ui_pass "$name: at ${width:-?} px and 175 % text no row cut (${fit#Panel Measure result: })"
  fi
  if [ "$name" = docked-wide ]; then
    if [ -n "$width" ] && [ "$width" -ge 450 ]; then
      ui_pass "$name: the panel is $width px wide"
    else
      ui_fail "$name: the panel is ${width:-?} px wide, not the 600 px dock asked for"
    fi
  fi
done
unset MITCAD_TEST_SYSTEM_TEXT_SIZE
echo "pictures: $shots"
ls "$shots"/measure-highlight-*.png 2> /dev/null | sed 's/^/     /'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Measure highlighted result row'
