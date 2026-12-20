#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/MessageBand.cpp tools/cli
# check-all sources: core/model-api/src/drafting_fonts.rs core/drafting/src/shx core/drafting/fonts
# check-all sources: tools/ui-scripts/drafting-fonts.mitcad-ui tools/ui-scripts/drafting-fonts.json
# Shape fonts and their substitution (mitcad#4903) through the real UI,
# the shared input script tools/ui-scripts/drafting-fonts.mitcad-ui (also
# run by tools/ui-windows-drafting-fonts-test.ps1 and
# tools/ui-macos-drafting-fonts-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-fonts.json), a DXF file whose text
# styles name shape fonts, a font folder with a source font of the test's
# own and a font map, all written here: the drawing opened reports its 4
# fonts substituted or not found in one warning, whose row in the message
# history opens Font Substitutions; opened again, it says nothing again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-fonts-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-fonts.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-fonts.json" --save "$work/drafting.mitcad" || exit 1
# Text styles naming a font that is there, one its family stands in for,
# one the map gives, one that falls to the default font and a big font
# that is not there.
printf '%s\n' 0 SECTION 2 HEADER 9 '$DWGCODEPAGE' 3 ANSI_1252 0 ENDSEC \
  0 SECTION 2 TABLES 0 TABLE 2 STYLE \
  0 STYLE 5 30 2 Notes 70 0 40 0 41 1 3 romans.shx \
  0 STYLE 5 31 2 Title 70 0 40 0 41 1 3 simplex \
  0 STYLE 5 32 2 Labels 70 0 40 0 41 1 3 ISOCP.SHX \
  0 STYLE 5 33 2 Odd 70 0 40 0 41 1 3 nofont.shx \
  0 STYLE 5 34 2 Asian 70 0 40 0 41 1 3 romans.shx 4 gbcbig.shx \
  0 ENDTAB 0 ENDSEC \
  0 SECTION 2 ENTITIES 0 LINE 5 40 8 0 10 0 20 0 11 100 21 0 0 ENDSEC 0 EOF > "$work/fonts.dxf"
# The font folder: a source font of the test's own (one letter, A).
mkdir -p "$work/fonts"
printf '%s\n' '; the test'"'"'s own font' '*0,4,Test Roman' '10,2,0,0' '*65,6,ua' '0A4,2,8,(4,-10),0' \
  > "$work/fonts/romans.shp"
printf 'isocp.shx;romans.shx\n' > "$work/drafting-fonts.txt"
export MITCAD_DRAFTING_DXF=$work/fonts.dxf
export MITCAD_DRAFTING_FONTS=$work/fonts
export MITCAD_DRAFTING_FONT_MAP=$work/drafting-fonts.txt
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-fonts.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting fonts driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drafting fonts: 4 of 5 substituted, 1 missing' 'the drawing reported its fonts substituted or not found'
ui_expect_log 'Font substitutions opened: ' "the warning's row opened Font Substitutions"
ui_expect_log 'TestDriver: done' 'the substitutions were reported once, their details opened from the history'
ui_finish 'UI drafting fonts'
