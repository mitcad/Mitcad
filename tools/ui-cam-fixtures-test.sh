#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamTable.cpp app/view/CamTableOverlay.cpp core/cam/src/collision/fixtures.rs core/model/src/document/cam/fixtures.rs
# check-all sources: app/cam/CamLibrariesDialog.cpp core/model/src/document/cam/fixture_library.rs
# check-all sources: tools/ui-scripts/cam-fixtures.mitcad-ui tools/ui-scripts/cam-fixtures.json
# A setup's fixtures (FX2, docs/cam.md "Fixtures"): two jaws picked in New
# Setup, the cutter running into one told by Generate and Simulate, drawn
# while Simulate is open; a jaw saved as a fixture of the library and put
# into the job (tools/ui-scripts/cam-fixtures.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh). UI_SHOTS=dir keeps the
# pictures of the panel and the player.
# Usage: tools/ui-cam-fixtures-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-fixtures.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
"$CLI" run "$here/ui-scripts/cam-fixtures.json" --save "$WORK/cam-fixtures.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
mkdir -p "$WORK/cam-library"
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-fixtures.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-fixtures.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
[ -z "${UI_SHOTS:-}" ] || cp "$WORK"/*.png "$UI_SHOTS"/
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM fixtures driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the jaws picked, the crash told and drawn, gone after"
ui_finish "UI CAM fixtures: picked in New Setup, checked by Generate and Simulate, drawn, saved and inserted"
