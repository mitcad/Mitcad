#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/MessageBand.cpp tools/cli
# check-all sources: core/model-api/src/drafting_fonts.rs core/drafting/src/shx core/drafting/fonts
# check-all sources: tools/ui-scripts/drafting-fonts.mitcad-ui tools/ui-scripts/drafting-fonts.json
# Shape fonts and their substitution (mitcad#4903): the shared input
# script tools/ui-scripts/drafting-fonts.mitcad-ui of
# tools/ui-drafting-fonts-test.sh in the Qt frontend, with the same DXF
# file, font folder and font map: one warning counts the fonts substituted
# or not found, its row in the message history opens Font Substitutions.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-fonts-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
work=$UI_OUT/files
export MITCAD_TEST_WORK=$work
mkdir -p "$work/fonts"
"$cli" run "$here/ui-scripts/drafting-fonts.json" --save "$work/drafting.mitcad" || exit 1
printf '%s\n' 0 SECTION 2 HEADER 9 '$DWGCODEPAGE' 3 ANSI_1252 0 ENDSEC \
  0 SECTION 2 TABLES 0 TABLE 2 STYLE \
  0 STYLE 5 30 2 Notes 70 0 40 0 41 1 3 romans.shx \
  0 STYLE 5 31 2 Title 70 0 40 0 41 1 3 simplex \
  0 STYLE 5 32 2 Labels 70 0 40 0 41 1 3 ISOCP.SHX \
  0 STYLE 5 33 2 Odd 70 0 40 0 41 1 3 nofont.shx \
  0 STYLE 5 34 2 Asian 70 0 40 0 41 1 3 romans.shx 4 gbcbig.shx \
  0 ENDTAB 0 ENDSEC \
  0 SECTION 2 ENTITIES 0 LINE 5 40 8 0 10 0 20 0 11 100 21 0 0 ENDSEC 0 EOF > "$work/fonts.dxf"
printf '%s\n' '; the test'"'"'s own font' '*0,4,Test Roman' '10,2,0,0' '*65,6,ua' '0A4,2,8,(4,-10),0' \
  > "$work/fonts/romans.shp"
printf 'isocp.shx;romans.shx\n' > "$work/drafting-fonts.txt"
export MITCAD_DRAFTING_DXF=$work/fonts.dxf
export MITCAD_DRAFTING_FONTS=$work/fonts
export MITCAD_DRAFTING_FONT_MAP=$work/drafting-fonts.txt
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-fonts.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-fonts --ui=qt --no-recovery --no-mcp --open "$work/drafting.mitcad"
ui_expect_log '^Drafting fonts: 4 of 5 substituted, 1 missing$' 'the drawing reported its fonts substituted or not found'
ui_expect_log '^Font substitutions opened: ' "the warning's row opened Font Substitutions"
ui_expect_log '^TestDriver: done' 'the substitutions were reported once, their details opened from the history'
ui_expect_no_log 'TestDriver: FAIL' 'no failed font assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting fonts'
