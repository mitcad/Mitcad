#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/print/MakeBodyCard.cpp app/MainWindowMake.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/document/print_bed.rs tools/cli
# The Make card's Lay Flat (mitcad#2910) on macOS in Qt, the shared input
# script tools/ui-scripts/make-card-lay-flat.mitcad-ui as
# tools/ui-make-card-lay-flat-test.sh runs it on Linux: the body selected on
# the Make tab shows its card with On the bed Automatic and Lay Flat
# greyed; its top selected, Lay Flat sets the top as the body's print
# orientation; the design saved keeps it with the body (print_bed_face
# F1:top), and undo takes it away.
# Usage: tools/ui-macos-make-card-lay-flat-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> <output directory>" >&2
  exit 2
fi
cli=$2
ui_init "$1" "$3"
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
file=$MITCAD_TEST_WORK/make-card-lay-flat.mitcad
"$cli" run "$here/ui-scripts/make-card-lay-flat.json" --save "$file" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log" >&2; exit 1; }
MITCAD_TEST_STEP_MS=100 MITCAD_TEST_INPUT=$here/ui-scripts/make-card-lay-flat.mitcad-ui \
  ui_run_app make-card-lay-flat --ui=qt --no-recovery --no-mcp --open "$file"
ui_expect_log '^TestDriver: done' "the Make card's Lay Flat lays the body on the selected face"
for problem in '^TestDriver: FAIL' 'OCCT view event failed:'; do
  ui_expect_no_log "$problem" "no $problem"
done
if [ "$UI_FAILURES" -gt 0 ]; then ui_log_tail; exit 1; fi
face=$(python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))["bodies"][0].get("print_bed_face"))' "$file")
[ "$face" = "F1:top" ] || { echo "FAIL: the file keeps $face, not F1:top" >&2; exit 1; }
echo "ok   the file keeps F1:top as the body's print bed face"
echo "PASS: the Make card's Lay Flat in Qt on macOS"
