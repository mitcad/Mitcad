#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamTracePanel.cpp app/cam/CamOperationSections.cpp
# check-all sources: core/model-cam/src/document/cam/trace.rs core/cam/src/ops/trace.rs
# check-all sources: tools/ui-scripts/cam-trace.mitcad-ui tools/cli/tests/cam_trace.json
# Trace's panel (app/COMMANDS.md "Trace's panel"), the input script
# tools/ui-scripts/cam-trace.mitcad-ui on the design of
# tools/cli/tests/cam_trace.json with its saved Trace 1: the panel opens with
# the saved Line Width, refuses it beside a Bottom, keeps the sketch picked
# whole; a new one of the circle with the end mill beside the line; a typed
# text; all generate.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-trace-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-trace.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-trace.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/cli/tests/cam_trace.json" --save "$WORK/cam-trace.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the plate and its lines"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-trace.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM trace driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Trace's values kept, one beside a line, one of a typed text"
ui_finish "UI CAM trace: the panel's Line Width, Sideways Compensation and typed text"
