#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp app/cam/CamManualCode.cpp
# check-all sources: app/cam/MainWindowCam.cpp app/view/CamToolpathOverlay.cpp
# check-all sources: core/model/src/cam core/model-cam/src/cam core/model-cam/src/document/cam.rs core/model-cam/src/document/cam/paste.rs
# check-all sources: tools/ui-scripts/cam-points-profile-delete.mitcad-ui tools/ui-scripts/cam-turning.json
# A lathe setup's points profiles deleted from the Browser (mitcad#2817,
# app/COMMANDS.md "Points profiles deleted from the Browser"), the input
# script tools/ui-scripts/cam-points-profile-delete.mitcad-ui on a block
# turned on a lathe (tools/ui-scripts/cam-turning.json): a profile that a
# Turn Roughing and a Turn Finishing follow stays, the message naming
# both; unused profiles go by the Delete key and the menu, one undo step
# each, the toolpaths up to date; a profile and a block of manual G-code
# in one selection both go; a profile with the operations that follow it
# goes after them. An operation that follows a profile, pasted or dragged
# into a setup whose profile has the same number, follows none there and
# the message names it (mitcad#6638).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-points-profile-delete-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-points-profile-delete.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-points-profile-delete.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-turning.json" --save "$WORK/cam-points-profile-delete.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-points-profile-delete.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM points profile delete driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "a profile in use refused naming its operations; unused ones deleted and undone; with manual G-code"
ui_finish "UI CAM points profiles: deleted from the Browser"
