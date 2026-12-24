#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/Sketch3dEditing.cpp app/sketch/Sketch3dController.hpp app/sketch/Sketch3dTools.cpp
# check-all sources: app/sketch/KeepSelection.cpp app/MainWindow.cpp app/MainWindowSketch3d.cpp
# check-all sources: tools/ui-scripts/sketch3d-construction.mitcad-ui tools/ui-scripts/sketch3d-construction.json
# check-all sources: tools/cli core/sketch core/model-api
# Construction (X) on the selected curves of a 3D sketch (mitcad#5957, MitCad
# Cloud report 2299) through the real UI, the input script
# tools/ui-scripts/sketch3d-construction.mitcad-ui: with five lines of
# 3DSketch1 selected and no tool running, X makes them construction curves
# in one undo step and leaves the fitted spline through the same points
# ordinary; Construction again makes them ordinary; Undo brings them back;
# Keep Selection off clears the selection afterwards; with nothing selected
# X turns the mode for new geometry over and the hint says so. Run on the
# design mitcad-cli makes (tools/ui-scripts/sketch3d-construction.json),
# and on the reporter's design when the private test files have it
# (MITCAD_MITCAD_REPORTED, cloud-2299/: the archive 2b5abda6 or the design
# 6473042c, found by their content ids; never committed; that part is
# skipped without the folder and failed when the folder has neither).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch3d-construction-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-sketch3d-construction
mkdir -p "$work/unpacked"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

"$cli" run "$here/ui-scripts/sketch3d-construction.json" --save "$work/made.mitcad" || exit 1
designs=(made)

# The reporter's design: in the reporter's archive (2b5abda6), or filed
# unpacked (6473042c).
reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/cloud-2299"
for candidate in "$reported"/*.zip; do
  if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 2b5abda6 ]; then
    (cd "$work/unpacked" && cmake -E tar xf "$candidate") || ui_fail 'the reported archive was not unpacked'
    break
  fi
done
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 6473042c ] && { design=$candidate; break; }
done < <(find "$work/unpacked" "$reported" -name '*.mitcad' 2> /dev/null | sort)
if [ -n "$design" ]; then
  cp -f "$design" "$work/reported.mitcad"
  designs+=(reported)
elif [ -n "$(find "$reported" -maxdepth 1 -type f \( -name '*.zip' -o -name '*.mitcad' \) 2> /dev/null)" ]; then
  # The test files have the report's folder: a design not found there is a
  # failure, not a skip.
  ui_fail "the test files' folder of the report holds neither the archive 2b5abda6 nor the design 6473042c"
else
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/cloud-2299)"
fi

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch3d-construction.mitcad-ui
ui_start_display
for name in "${designs[@]}"; do
  echo "--- $name design"
  ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/$name.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the 3D sketch Construction driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$name: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log '3D sketch edit construction on c' "$name: X made the selected lines construction curves"
  ui_expect_log '3D sketch edit construction off c' "$name: Construction again made them ordinary"
  ui_expect_log 'Undo: Construction in 3DSketch1' "$name: Undo brought the construction lines back"
  ui_expect_log '3D sketch Construction: the selection is cleared (Keep selection off)' \
    "$name: Keep Selection off cleared the selection"
  ui_expect_log '3D sketch Construction hint: New geometry is construction geometry (X).' \
    "$name: with nothing selected X turned the mode on and said so"
  ui_expect_log '3D sketch Construction hint: New geometry is normal geometry (X).' \
    "$name: X again turned it off and said so"
  ui_expect_log 'TestDriver: done' "$name: the script ran to its end"
  cp -f "$UI_LOG" "$work/$name.log"
done
ui_finish 'UI 3D sketch Construction (X) on selected curves'
