#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/Ribbon.cpp app/framework/Ribbon.hpp app/framework/CommandLayout.cpp
# check-all sources: app/framework/RibbonFit.cpp app/framework/RibbonLabels.cpp app/framework/TestDriver.cpp
# check-all sources: app/framework/TestDriverSketch.cpp app/resources/layout/default.json tools/cli
# check-all sources: core/drafting/src/command core/model-api/src/drafting_line.rs
# check-all sources: tools/ui-scripts/drafting-sheet-ribbon.mitcad-ui tools/ui-scripts/drafting-sheet-ribbon.json
# check-all sources: tools/ui-scripts/drafting-sheet-ribbon-docked.mitcad-ui
# The Drafting tab beside the Drawing tab on a sheet (mitcad#6208): the
# shared input scripts of tools/ui-drafting-sheet-ribbon-test.sh in the Qt
# frontend, drafting-sheet-ribbon.mitcad-ui in the Floating layout and
# drafting-sheet-ribbon-docked.mitcad-ui in the Docked one. The pictures of
# both tabs, light and dark, are kept in <output>/files. Two starts: the
# layout is chosen at the start.
# Usage: tools/ui-macos-drafting-sheet-ribbon-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-sheet-ribbon-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files MITCAD_TEST_PICTURES=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-sheet-ribbon.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
# Icons only at the start, as on Linux and Windows: with the labels the Model
# tab's Draw folds in a narrow window, and Sketch Mode's button with it; the
# steps choose the labels for the pictures. On macOS Qt names the settings
# folder by the organization domain (main.cpp).
mkdir -p "$MITCAD_SETTINGS_DIR/mitcad.org"
printf '[appearance]\nribbonLabels=icons\n' > "$MITCAD_SETTINGS_DIR/mitcad.org/Mitcad.ini"
for layout in floating docked; do
  steps=drafting-sheet-ribbon
  [ "$layout" = docked ] && steps=drafting-sheet-ribbon-docked
  MITCAD_TEST_INPUT=$here/ui-scripts/$steps.mitcad-ui \
    ui_run_app "drafting-sheet-ribbon-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout" \
    --open "$MITCAD_TEST_WORK/drafting.mitcad"
  ui_expect_log '^Ribbon tabs: DRAWING, DRAFTING [(]shown DRAWING[)]$' "a sheet shows both tabs, Drawing first ($layout)"
  ui_expect_log '^TestDriver: done' "the Drafting tab on a sheet ($layout)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed assertion of the Drafting tab on a sheet ($layout)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: Qt Drafting tab on a drawing's sheet"
