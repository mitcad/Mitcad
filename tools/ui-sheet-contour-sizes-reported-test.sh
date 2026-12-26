#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: core/model/src/sheet core/model-leaves/src/sheet core/model/src/features core/model-leaves/src/features
# check-all sources: tools/ui-scripts/sheet-contour-sizes-reported.mitcad-ui
# Contour Flange's sizes in the view and its Tear bend relief (mitcad#4052)
# on the reported design of MitCad Cloud report #1507, when the private
# test files have it (MITCAD_MITCAD_REPORTED, cloud-1507/; never committed;
# its archive or design found by their content ids, the test skipped
# without them): SheetContourFlange1 edited shows Start Offset 35 mm and
# End Offset 50 mm on the edge and no Angle or Length; Own Bend Relief
# shows the relief's Width and Depth; Tear hides them, builds, and OK
# keeps it (the input script
# tools/ui-scripts/sheet-contour-sizes-reported.mitcad-ui says how).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-contour-sizes-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

folder="${MITCAD_MITCAD_REPORTED:-/nonexistent}/cloud-1507"
design_file=""
for candidate in "$folder"/*.mitcad; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = aafb6dbc ] && { design_file=$candidate; break; }
done
archive=""
if [ -z "$design_file" ]; then
  for candidate in "$folder"/*.zip; do
    [ -f "$candidate" ] && [ "$(content_id "$candidate")" = b03d517e ] && { archive=$candidate; break; }
  done
fi
if [ -z "$design_file" ] && [ -z "$archive" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/cloud-1507)"
  echo "PASS: UI Contour Flange's sizes and Tear on the reported design (skipped)"
  exit 0
fi

mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sheet-contour-sizes-reported.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
mkdir -p "$work/reported"
design=""
if [ -n "$design_file" ]; then
  cp "$design_file" "$work/reported/reported.mitcad" || ui_fail 'the reported design was not copied'
  design=$work/reported/reported.mitcad
else
  (cd "$work/reported" && cmake -E tar xf "$archive") || ui_fail 'the reported archive was not unpacked'
  while IFS= read -r candidate; do
    [ "$(content_id "$candidate")" = aafb6dbc ] && { design=$candidate; break; }
  done < <(find "$work/reported" -name '*.mitcad' | sort)
fi
[ -n "$design" ] || ui_fail 'the reported archive holds no design aafb6dbc'

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-contour-sizes-reported.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Contour Flange sizes driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Editing F13 with Contour Flange' 'the contour flange opened in Contour Flange'
ui_expect_log 'Edited F13' 'OK keeps the Tear'
ui_expect_log 'TestDriver: done' 'the offsets and the relief shown in the view; Tear hides the relief sizes'
ui_finish "UI Contour Flange's sizes and Tear on the reported design"
