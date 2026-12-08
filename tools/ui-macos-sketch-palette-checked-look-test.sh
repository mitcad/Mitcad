#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchPalette.cpp app/sketch/SketchPalette.hpp app/sketch/PaletteFamilyButton.cpp
# check-all sources: app/sketch/PaletteSymbolFilter.cpp app/framework/GlassCard.cpp app/framework/AppTheme.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-palette-checked-look.mitcad-ui tools/ui-scripts/sketch-blend-curve.json
# The Sketch Palette's checked buttons (mitcad#3709) in the Qt frontend on
# macOS, as tools/ui-sketch-palette-checked-look-test.sh on Linux: the
# shared steps tools/ui-scripts/sketch-palette-checked-look.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/sketch-blend-curve.json),
# in the Docked and the Floating layout, in the light and the dark theme.
# For a family's variant (Rectangles > 2-Point Rounded Rectangle), Point,
# Center to Center Slot and Tangent the palette logs the button drawn with
# its icon inside the accent outline, no fill.
# Usage: bash tools/ui-macos-sketch-palette-checked-look-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-sketch-palette-checked-look-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-blend-curve.json" --save "$MITCAD_TEST_WORK/palette-checked-look.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
# The scheme the theme asks for, not the one a test variable would force.
unset MITCAD_TEST_COLOR_SCHEME
# On macOS Qt names the settings folder by the organization domain
# (main.cpp).
mkdir -p "$MITCAD_SETTINGS_DIR/nocodo.fi"
LOOK='outline accent yes, fill accent no, icon shown yes'
for run in "docked light" "docked dark" "floating light" "floating dark"; do
  read -r layout theme <<< "$run"
  name=palette-checked-look-$layout-$theme
  echo "=== The $layout layout, the $theme theme"
  # Written afresh for each start: one [appearance] group (mitcad#2196).
  printf '[appearance]\ntheme=%s\nribbonLabels=icons\n' "$theme" > "$MITCAD_SETTINGS_DIR/nocodo.fi/Mitcad.ini"
  MITCAD_TEST_PALETTE_THEME=$theme MITCAD_TEST_INPUT=$here/ui-scripts/sketch-palette-checked-look.mitcad-ui \
    MITCAD_TEST_STEP_MS=100 \
    ui_run_app "$name" --ui=qt --no-recovery --no-mcp "--chrome=$layout" \
    --open "$MITCAD_TEST_WORK/palette-checked-look.mitcad"
  ui_expect_log "^Theme: $theme \\(preference" "$name: the $theme theme is taken"
  for button in paletteFamily_Rectangles 'paletteCreate_sketch\.point' 'paletteCreate_sketch\.slot' \
      'palette_sketch\.constraint\.tangent'; do
    ui_expect_log "^Palette $button checked look: $LOOK" \
      "$name: $button shows its icon inside the accent outline, no fill"
  done
  ui_expect_log '^TestDriver: done' "$name: the shared steps ran to their end"
  ui_expect_no_log 'TestDriver: FAIL' "$name: no failed assertion"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: the Sketch Palette'"'"'s checked buttons show their icons inside the accent outline, Docked and Floating, light and dark'
