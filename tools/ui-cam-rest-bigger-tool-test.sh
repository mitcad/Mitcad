#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/CamToolFit.cpp app/cam/CamToolFit.hpp app/cam/MainWindowCam.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandSession.cpp
# check-all sources: core/cam/src/ops core/model/src/cam core/model-cam/src/cam core/model-cam/src/document/cam.rs tools/cli
# check-all sources: tools/ui-scripts/cam-rest-bigger-tool.mitcad-ui tools/ui-scripts/cam-rest-bigger-tool.json
# Rest Machining's Bigger Tool (mitcad#2822, GitHub mitcad/Mitcad#881;
# app/COMMANDS.md "The CNC group"), the input script
# tools/ui-scripts/cam-rest-bigger-tool.mitcad-ui on a router with a 20 mm,
# a 6 mm flat, a 6 mm bull nose and a 3 mm end mill, a pocket cut by the
# 20 mm one and two rest operations by the 6 mm one saved without a valid
# bigger tool (tools/ui-scripts/cam-rest-bigger-tool.json): the saved
# operations flagged and corrected; a new one offered only the 20 mm end
# mill, none chosen and OK refused until it is, cleared by a Tool change;
# all of them generated on the pocket's floor; a setup whose machine has
# nothing larger refused at Bigger Tool.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-rest-bigger-tool-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-rest-bigger-tool.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-rest-bigger-tool.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-rest-bigger-tool.json" --save "$WORK/cam-rest-bigger-tool.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-rest-bigger-tool.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM rest bigger tool driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "saved rest operations flagged and corrected, only larger tools offered, OK waiting for one, generated"
ui_finish "UI CAM rest bigger tool: Rest Machining asks for a tool larger than its own and generates with it"
