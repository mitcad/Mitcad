#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamThreadMillPanel.cpp app/cam/CamOperationSections.cpp
# check-all sources: core/model-cam/src/document/cam/thread_mill.rs core/cam/src/ops/thread_mill.rs
# check-all sources: tools/ui-scripts/cam-thread-mill.mitcad-ui tools/cli/tests/cam_thread_mill.json
# Thread Milling's panel (app/COMMANDS.md "Thread Milling's panel"), the
# input script tools/ui-scripts/cam-thread-mill.mitcad-ui on the design of
# tools/cli/tests/cam_thread_mill.json with its saved operations: the hole's
# own thread told under Thread, the depth and the passes worked out; a depth
# out of range refused; a size chosen for the plain hole; all generate.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-thread-mill-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-thread-mill.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-thread-mill.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/cli/tests/cam_thread_mill.json" --save "$WORK/cam-thread-mill.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the plate and its threads"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-thread-mill.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM thread mill driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the hole's own thread told, a size chosen for a plain hole"
ui_finish "UI CAM thread mill: the panel's thread, depth and passes"
