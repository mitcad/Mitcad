#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/MainWindowCamTurning.cpp app/cam/CamToolpaths.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp app/view/CamToolpathOverlay.cpp
# check-all sources: core/model/src/cam core/model-cam/src/cam core/model-cam/src/document/cam.rs
# check-all sources: tools/ui-scripts/cam-points-profile-edit.mitcad-ui tools/ui-scripts/cam-turning.json
# A lathe setup's points profiles edited from the operation, copied and
# shown (mitcad#2767, app/COMMANDS.md "Points profiles edited, copied and
# shown"), the input script tools/ui-scripts/cam-points-profile-edit.mitcad-ui
# on a block turned on a lathe (tools/ui-scripts/cam-turning.json): Edit…
# beside Turn Roughing's Geometry keeps the roughing, opens Points Profile
# on its profile and the roughing again after it; a profile's Browser row
# opens Points Profile, Save as a New Profile adds a copy with the
# toolpaths up to date; the eyes change only what is drawn.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-points-profile-edit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-points-profile-edit.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-points-profile-edit.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-turning.json" --save "$WORK/cam-points-profile-edit.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-points-profile-edit.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM points profile driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Edit… from the roughing and back; a copy from the Browser; the eyes"
ui_finish "UI CAM points profiles: edited from the operation, copied and shown"
