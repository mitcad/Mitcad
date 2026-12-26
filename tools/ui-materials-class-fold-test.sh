#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/print/MaterialsDialog.cpp app/print/PrintLibrary.cpp app/commands/MaterialCommands.cpp
# check-all sources: app/browser/BrowserController.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-leaves/src/material.rs core/model/src/document/materials.rs
# The Materials window's classes fold and open by their arrows
# (mitcad#3179, GitHub #938), on a private Xvfb display: the test driver's
# script tools/ui-scripts/materials-class-fold.mitcad-ui (shared with the
# macOS test; it says what it does: the Material tool's Material Library…,
# This design's FDM Plastics folded by its arrow, kept folded across a
# refresh, opened by a search with its matches and folded again when the
# search is cleared, then opened by its arrow) on a design mitcad-cli makes
# from tools/ui-scripts/materials-class-fold.json. The pictures stay in
# build/ui-materials-class-fold-pictures (UI_PICTURES).
# Usage: tools/ui-materials-class-fold-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
ROOT=$(cd "$here/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-materials-class-fold.XXXXXX")
PICTURES=${UI_PICTURES:-$ROOT/build/ui-materials-class-fold-pictures}
mkdir -p "$PICTURES"
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
"$CLI" run "$here/ui-scripts/materials-class-fold.json" --save "$WORK/fold.mitcad" > "$WORK/setup.log" 2>&1 || {
  cat "$WORK/setup.log" >&2
  exit 1
}
# The user's library in the test's own folder: no materials of the user's.
export MITCAD_PRINT_LIBRARY_DIR=$WORK/print-library
export MITCAD_TEST_WORK=$PICTURES
ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/materials-class-fold.mitcad-ui MITCAD_TEST_STEP_MS=70 \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$WORK/fold.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2>/dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail "materials class fold driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "FDM Plastics folded and opened by its arrow, kept across a refresh and a search"
echo "PASS: materials class fold (pictures in $PICTURES)"
