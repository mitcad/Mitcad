#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/MainWindowCamRouter.cpp app/cam/MainWindowCamTurning.cpp
# check-all sources: app/framework/PanelDefaults.cpp app/framework/CommandPanel.cpp app/framework/CommandSession.cpp
# check-all sources: tools/cli tools/ui-scripts/cam-no-make-default.mitcad-ui
# check-all sources: tools/ui-scripts/cam-no-make-default.json
# CNC choices that belong to one design or setup offer no Make Default
# (mitcad#6332, app/COMMANDS.md "No Make Default on choices of one design or
# setup"), the input script tools/ui-scripts/cam-no-make-default.mitcad-ui on
# a board with two Router Edges, a lathe setup with a points profile and a
# router setup with a pocket (tools/ui-scripts/cam-no-make-default.json): a
# right-click on Router Edge, Rest Machining's Operation and Bigger Tool, and
# Points Profile's Profile opens no menu, and a Router Edge made default
# before is not used.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-no-make-default-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-no-make-default.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
# The made defaults of the settings are used (the library turns them off).
export MITCAD_PANEL_DEFAULTS=1
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-no-make-default.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
# Defaults made before: a Router Edge, as an earlier version offered it, and
# a Spindle, which shows that the settings are read.
mkdir -p "$UI_CONFIG/Mitcad"
printf '%s\n' '' '[panel-defaults]' 'make.cam_router_edge\router_edge=F2' 'make.cam_router_edge\spindle=ccw' \
  >> "$UI_CONFIG/Mitcad/Mitcad.conf"
"$CLI" run "$here/ui-scripts/cam-no-make-default.json" --save "$WORK/cam-no-make-default.mitcad" \
  > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-no-make-default.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM no Make Default driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "no Make Default on Router Edge, Operation, Bigger Tool and Profile; the made Router Edge not used"
ui_finish "UI CAM no Make Default: choices of one design or setup offer none"
