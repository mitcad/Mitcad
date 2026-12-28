#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamTurning.cpp app/cam/CamThreadMillPanel.cpp app/browser/BrowserPanel.cpp app/framework/CommandSession.cpp
# check-all sources: core/model-cam/src/document/cam/model_threads.rs core/model-cam/src/document/cam/turning.rs core/model-cam/src/document/cam/auto_values.rs
# check-all sources: core/model/src/document/cosmetic_threads.rs core/model/src/document/threads.rs core/model/src/thread_mates.rs core/model-api/src/cam.rs tools/cli
# check-all sources: tools/ui-scripts/cam-model-thread.mitcad-ui tools/ui-scripts/cam-model-thread.json
# Turn Threading from the thread the model has on the picked face
# (mitcad#7221) on macOS, the same input script as the Linux and Windows
# tests' (tools/ui-scripts/cam-model-thread.mitcad-ui): the face fills the
# standard, the size, the hand and the length; a size of the user's stays
# with a warning in the panel and on the Browser row, whose button takes the
# model's; what was typed before the pick is not overwritten.
# Usage: tools/ui-macos-cam-model-thread-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-cam-model-thread}"
UI_TIMEOUT=180
mkdir -p "$UI_OUT/files"
"$2" run "$here/ui-scripts/cam-model-thread.json" --save "$UI_OUT/files/cam-model-thread.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$UI_OUT/files MITCAD_CAM_LIBRARY_DIR=$UI_OUT/files/cam-library \
  MITCAD_TEST_INPUT=$here/ui-scripts/cam-model-thread.mitcad-ui \
  ui_run_app cam-model-thread --ui=qt --no-native-dialogs --no-recovery --no-mcp \
  --open "$UI_OUT/files/cam-model-thread.mitcad"
ui_expect_log 'TestDriver: done' "the face's thread, a size over it, the warning and its button, a typed Z End kept"
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
