#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/MainWindowCamStock.cpp app/cam/CamStock.cpp
# check-all sources: app/cam/MainWindowCamPlayer.cpp app/cam/CamPlayerDock.cpp app/cam/CamStockWords.cpp
# check-all sources: app/view/CamStockOverlay.cpp core/cam/src/turning core/model-cam/src/document/cam
# check-all sources: tools/ui-scripts/cam-bar-only.mitcad-ui tools/ui-scripts/cam-bar-only.json
# A lathe job without a model (mitcad#2816, app/COMMANDS.md "A lathe job
# without a model"), the input script tools/ui-scripts/cam-bar-only.mitcad-ui
# on an empty design holding only a lathe (tools/ui-scripts/cam-bar-only.json):
# a setup on the bar alone with a stepped points profile, Turn Facing, Turn
# Roughing and Turn Finishing following it, Generate, and Simulate in the
# player: the bar's turned section played to the end, compared with the
# profile, no gouge; the material left in words in inches after the design's
# unit is changed there, in millimetres after its Undo (mitcad#6636).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-bar-only-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-bar-only.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-bar-only.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-bar-only.json" --save "$WORK/cam-bar-only.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-bar-only.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM bar-only driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the bar alone faced, roughed and finished to a points profile, simulated in the player"
ui_finish "UI CAM without a model: the bar alone simulated in the player"
