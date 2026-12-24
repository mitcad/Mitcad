#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowSendToService.cpp app/files/ManufacturingServices.cpp app/framework/ShowFile.cpp core/model-api/src/quote_package.rs core/zip tools/cli
# check-all sources: tools/ui-scripts/send-to-service.mitcad-ui tools/ui-scripts/send-to-service.json
# Send to a manufacturing service (mitcad#2043) through the real UI: the
# shared input script tools/ui-scripts/send-to-service.mitcad-ui (also run
# by tools/ui-windows-send-to-service-test.ps1 and
# tools/ui-macos-send-to-service-test.sh) on a design that mitcad-cli makes.
# Then the Zips as the service gets them: the sheet-metal body's STEP and
# Flat Pattern DXF, two solids' STEP files with the drawing of one, in
# millimetres, and nothing else; the refused surface left no file.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-send-to-service-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-send-to-service.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/send-to-service.mitcad-ui
design=$work/vise.mitcad
"$cli" run "$here/ui-scripts/send-to-service.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-native-dialogs --no-mcp --open "$design"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Send to a manufacturing service timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Send to a manufacturing service (mitcad#2043): every step of the script'

# zip_names zip: the names in a zip, one per line.
zip_names() { python3 -I -c 'import sys, zipfile; print("\n".join(zipfile.ZipFile(sys.argv[1]).namelist()))' "$1"; }
# zip_text zip name: a file of a zip.
zip_text() { python3 -I -c 'import sys, zipfile; sys.stdout.buffer.write(zipfile.ZipFile(sys.argv[1]).read(sys.argv[2]))' "$1" "$2"; }
# in_zip zip name regex what: a line of a file of a zip.
in_zip() {
  zip_text "$1" "$2" > "$work/entry" || ui_fail "$2 cannot be read from the Zip"
  grep -aqE "$3" "$work/entry" || ui_fail "$2: $4"
  echo "ok   $2: $4"
}

sheet="$work/vise - Tray - JLCCNC.zip"
[ "$(zip_names "$sheet")" = $'Tray.step\nTray.dxf' ] || ui_fail "the sheet's Zip has: $(zip_names "$sheet")"
in_zip "$sheet" Tray.step 'SI_UNIT *\( *\.MILLI\. *, *\.METRE\. *\)' 'STEP in millimetres'
in_zip "$sheet" Tray.dxf 'CUT_OUTER' "the Flat Pattern's outline"

solids="$work/vise - JLCCNC.zip"
[ "$(zip_names "$solids")" = $'Jaw.step\nGuide.step\nJaw.pdf' ] || ui_fail "the solids' Zip has: $(zip_names "$solids")"
for body in Jaw Guide; do
  in_zip "$solids" "$body.step" 'SI_UNIT *\( *\.MILLI\. *, *\.METRE\. *\)' 'STEP in millimetres'
  in_zip "$solids" "$body.step" 'MANIFOLD_SOLID_BREP' 'a solid'
  in_zip "$solids" "$body.step" "'$body'" "the body's name"
done
in_zip "$solids" Jaw.pdf '^%PDF-' 'a PDF'

[ "$(find "$work" -maxdepth 1 -name '*.zip' | wc -l)" = 2 ] || ui_fail 'the refused surface left a Zip'
echo 'ok   the refused surface left no Zip'
ui_finish 'UI Send to a manufacturing service'
