#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowSendToService.cpp app/files/ManufacturingServices.cpp app/framework/ShowFile.cpp core/model-api/src/quote_package.rs core/zip tools/cli
# check-all sources: tools/ui-scripts/send-to-service.mitcad-ui tools/ui-scripts/send-to-service.json
# Send to a manufacturing service (mitcad#2043): the shared input script
# tools/ui-scripts/send-to-service.mitcad-ui of tools/ui-send-to-service-test.sh
# in the Qt frontend, then the Zips as the service gets them.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-send-to-service-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
UI_TIMEOUT=120
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK" || exit 1
sheet="$MITCAD_TEST_WORK/vise - Tray - JLCCNC.zip"
solids="$MITCAD_TEST_WORK/vise - JLCCNC.zip"
skin="$MITCAD_TEST_WORK/vise - Skin - JLCCNC.zip"
# An earlier run's files: the save dialog would ask about them.
rm -f -- "$sheet" "$solids" "$skin"
design=$MITCAD_TEST_WORK/vise.mitcad
"$2" run "$here/ui-scripts/send-to-service.json" --save "$design" || exit 1
MITCAD_TEST_LOG_URLS=1 MITCAD_TEST_INPUT=$here/ui-scripts/send-to-service.mitcad-ui \
  ui_run_app send-to-service --ui=qt --no-native-dialogs --no-recovery --no-mcp --open "$design"
ui_expect_log '^TestDriver: done' 'Send to a manufacturing service (mitcad#2043): every step of the script'
ui_expect_no_log 'TestDriver: FAIL' 'no failed driver assertion'
[ "$(unzip -Z1 "$sheet")" = $'Tray.step\nTray.dxf' ] || ui_fail "the sheet's Zip has: $(unzip -Z1 "$sheet")"
[ "$(unzip -Z1 "$solids")" = $'Jaw.step\nGuide.step\nJaw.pdf' ] || ui_fail "the solids' Zip has: $(unzip -Z1 "$solids")"
# in_zip zip name regex what: a line of a file of a zip.
in_zip() {
  unzip -p "$1" "$2" > "$MITCAD_TEST_WORK/entry" || ui_fail "$2 cannot be read from the Zip"
  LC_ALL=C grep -aqE "$3" "$MITCAD_TEST_WORK/entry" || ui_fail "$2: $4"
}
in_zip "$sheet" Tray.dxf 'CUT_OUTER' "the Flat Pattern's outline"
for body in Jaw Guide; do
  in_zip "$solids" "$body.step" 'SI_UNIT *\( *\.MILLI\. *, *\.METRE\. *\)' 'STEP in millimetres'
  in_zip "$solids" "$body.step" 'MANIFOLD_SOLID_BREP' 'a solid'
done
in_zip "$solids" Jaw.pdf '^%PDF-' 'a PDF'
[ ! -e "$skin" ] || ui_fail 'the refused surface left a Zip'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Send to a manufacturing service (mitcad#2043)'
