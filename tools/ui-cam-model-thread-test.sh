#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamTurning.cpp app/cam/CamThreadMillPanel.cpp app/browser/BrowserPanel.cpp app/framework/CommandSession.cpp
# check-all sources: core/model-cam/src/document/cam/model_threads.rs core/model-cam/src/document/cam/turning.rs core/model-cam/src/document/cam/auto_values.rs
# check-all sources: core/model/src/document/cosmetic_threads.rs core/model/src/document/threads.rs core/model/src/thread_mates.rs core/model-api/src/cam.rs tools/cli
# check-all sources: tools/ui-scripts/cam-model-thread.mitcad-ui tools/ui-scripts/cam-model-thread.json
# Turn Threading from the thread the model has on the picked face
# (mitcad#7221), the input script tools/ui-scripts/cam-model-thread.mitcad-ui:
# the face fills the standard, the size, the hand and the length; a size of
# the user's stays with a warning in the panel and on the Browser row, whose
# button takes the model's; what was typed before the pick is not
# overwritten.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-model-thread-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-model-thread.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-model-thread.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-model-thread.json" --save "$WORK/cam-model-thread.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-model-thread.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM model thread driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the face's thread, a size over it, the warning and its button, a typed Z End kept"
ui_finish "UI CAM model thread: Threading takes the thread of the picked face"
