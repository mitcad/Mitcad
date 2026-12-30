#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/framework/Selection.cpp app/framework/ModelShapes.cpp
# check-all sources: app/framework/CommandSession.cpp app/MainWindow.cpp core/model-cam/src/document/cam/work_axes.rs
# check-all sources: tools/cli tools/ui-scripts/cam-setup-fixed-axes.mitcad-ui
# check-all sources: tools/ui-scripts/cam-setup-fixed-axes.json
# A CAM setup's work axes kept as a fixed plane or a fixed axis
# (mitcad#6685, app/COMMANDS.md "A setup's fixed work axes in its panel"),
# the input script tools/ui-scripts/cam-setup-fixed-axes.mitcad-ui on a
# component placed turned with two such setups
# (tools/ui-scripts/cam-setup-fixed-axes.json): the panel shows the axes as
# picked, OK after another field's change keeps the work coordinates, and a
# face picked for Z takes the fixed plane's place.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-setup-fixed-axes-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-setup-fixed-axes.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-setup-fixed-axes.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-setup-fixed-axes.json" --save "$WORK/cam-setup-fixed-axes.mitcad" \
  > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-setup-fixed-axes.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM setup fixed axes driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the fixed axes shown as picked and kept by OK, and a face picked instead of one"
ui_finish "UI CAM setup: work axes kept as a fixed plane or axis stay when the setup is edited"
