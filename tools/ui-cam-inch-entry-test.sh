#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/CamHolePlanDialog.cpp app/cam/CamUnitTexts.cpp app/cam/CamMessages.cpp app/cam/MainWindowCam.cpp
# check-all sources: app/cam/MainWindowCamTurning.cpp app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/LengthUnits.cpp core/model-cam/src/document/cam/holes.rs core/model-cam/src/cam/hole_tools.rs tools/cli
# check-all sources: tools/ui-scripts/cam-inch-entry.mitcad-ui tools/ui-scripts/cam-inch-entry.json
# check-all sources: app/browser/BrowserPanel.cpp core/model-leaves/src/features/thread_table.rs
# What the CNC panels and Make Hole Operations take in an inch design
# (mitcad#6478, GitHub mitcad/Mitcad#1889; app/COMMANDS.md "More CNC texts
# in the design's unit"), the input script
# tools/ui-scripts/cam-inch-entry.mitcad-ui on
# tools/ui-scripts/cam-inch-entry.json: 0.25 and 0.25 in typed into Spot
# Diameter are both a quarter of an inch, a text that is no length is refused
# in words; New Setup's fixed stock size in inches; turning's Surface Speed in
# ft/min, stored in m/min, its made default the same speed in a millimeter
# design; Make Hole Operations on a hole tapped 1/2-14 NPT takes the 17.5 mm
# drill, and a 19.5 mm one is warned of (mitcad#7220).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-inch-entry-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-inch-entry.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
# The made default this test makes is used (the library turns them off).
export MITCAD_PANEL_DEFAULTS=1
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-inch-entry.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-inch-entry.json" --save "$WORK/cam-inch-entry.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-inch-entry.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM inch entry driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Spot Diameter, the fixed stock and Surface Speed in inches and feet"
ui_finish "UI CAM inch entry: Make Hole Operations, New Setup and turning take the design's unit"
