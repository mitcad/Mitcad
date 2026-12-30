#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamTurning.cpp core/model-cam/src/cam/threading.rs
# check-all sources: core/model-leaves/src/features/thread_table.rs core/model-api/src/threads.rs tools/cli
# check-all sources: tools/ui-scripts/cam-threading-side.mitcad-ui tools/ui-scripts/cam-threading-side.json
# Threading's Size follows its Side (mitcad#6312, app/COMMANDS.md "Turn
# Threading from the thread table and the picked face"), the input script
# tools/ui-scripts/cam-threading-side.mitcad-ui on a tube turned on a lathe
# (tools/ui-scripts/cam-threading-side.json): ISO Taper Pipe Threads (R, Rc)
# start at Rc in the bore and at R outside, Size lists the side's sizes
# only, another Side keeps the size, and an operation saved with the other
# side's designation keeps it listed in an edit.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-threading-side-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-threading-side.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-threading-side.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-threading-side.json" --save "$WORK/cam-threading-side.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-threading-side.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM threading side driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Rc sizes in the bore, R sizes outside, a saved R thread in the bore kept listed"
ui_finish "UI CAM threading: Size offers the taper pipe threads of the Side"
