#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamOperationSections.cpp
# check-all sources: core/model-cam/src/document/cam/bore.rs core/cam/src/ops/helical_bore.rs
# check-all sources: tools/ui-scripts/cam-helical-bore.mitcad-ui tools/cli/tests/cam_helical_bore.json
# Helical Bore's panel (mitcad#6014; app/COMMANDS.md "Helical Bore's
# panel"), the input script tools/ui-scripts/cam-helical-bore.mitcad-ui on
# the design of tools/cli/tests/cam_helical_bore.json with its saved
# Helical Bore 1: the panel opens with the saved values, refuses a 0 mm
# Pitch at the field, keeps the Hole Selection and the finishing pass on
# OK; a new one by a Diameter Range without picks; both generate.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-helical-bore-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-helical-bore.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-helical-bore.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/cli/tests/cam_helical_bore.json" --save "$WORK/cam-helical-bore.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the plate"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-helical-bore.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM helical bore driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Helical Bore's values kept, a new one by its Diameter Range"
ui_finish "UI CAM helical bore: the panel's Pitch, Ramping Angle and Finishing Pass, Hole Selection without picks"
