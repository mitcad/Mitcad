#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamTurning.cpp core/model-cam/src/cam/threading.rs core/model-cam/src/document/cam/turning.rs
# check-all sources: core/model/src/document/threads.rs core/model-api/src/cam.rs core/model-api/src/threads.rs core/cam/src/turning/ops.rs tools/cli
# check-all sources: tools/ui-scripts/cam-threading-2782.mitcad-ui tools/ui-scripts/cam-threading-2782.json
# Turn Threading from the thread table and the picked face (mitcad#2782,
# GitHub mitcad/Mitcad#852, app/COMMANDS.md "Turn Threading from the thread
# table and the picked face"), the input script
# tools/ui-scripts/cam-threading-2782.mitcad-ui on a tube turned on a lathe
# (tools/ui-scripts/cam-threading-2782.json): the face picked first, then a
# size, and the size first, then the face, each filling what it gives and
# keeping the rest; the automatic X2 of a taper pipe thread from the X1 and
# the Z span in the panel, after they are edited too; an explicit X2 sent
# as typed; the values reopened as sent; both threads generated; a bore
# face's diameter on the bore side.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-threading-2782-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-threading-2782.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-threading-2782.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-threading-2782.json" --save "$WORK/cam-threading.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-threading.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM threading driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "both fill orders, the automatic and the explicit X2, reopened, generated, a bore face"
ui_finish "UI CAM threading: the thread table and the picked face fill Threading's panel"
