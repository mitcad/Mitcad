#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/MainWindowCamTurning.cpp
# check-all sources: core/model/src/cam core/model-cam/src/cam core/model-cam/src/document/cam.rs core/model-api/src/cam.rs
# check-all sources: tools/ui-scripts/cam-turning-setup-change.mitcad-ui tools/ui-scripts/cam-turning.json
# A turning operation's Setup changed in its panel (mitcad#6641,
# app/COMMANDS.md "A turning operation's Setup changed in its panel"), the
# input script tools/ui-scripts/cam-turning-setup-change.mitcad-ui on a
# block turned on a lathe (tools/ui-scripts/cam-turning.json): two setups
# whose points profiles have the same number and different points; a Turn
# Finishing edited with the other setup chosen shows Geometry From model,
# then follows the profile picked there, in that setup, one undo step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-turning-setup-change-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-turning-setup-change.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-turning-setup-change.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-turning.json" --save "$WORK/cam-turning-setup-change.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-turning-setup-change.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM turning setup change driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "a finishing edited into the other setup with its profile, and back by Undo"
ui_finish "UI CAM turning: an operation's Setup changed in its panel"
