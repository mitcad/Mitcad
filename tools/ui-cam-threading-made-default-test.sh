#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamTurning.cpp app/framework/PanelDefaults.cpp app/framework/CommandSession.cpp
# check-all sources: core/model-leaves/src/features/thread_table.rs core/model-api/src/threads.rs tools/cli
# check-all sources: tools/ui-scripts/cam-threading-made-default.mitcad-ui
# check-all sources: tools/ui-scripts/cam-threading-made-default.json
# Threading from a made default Standard (mitcad#6324, app/COMMANDS.md "Turn
# Threading from the thread table and the picked face"), the input script
# tools/ui-scripts/cam-threading-made-default.mitcad-ui on a tube turned on a
# lathe (tools/ui-scripts/cam-threading-made-default.json): a new Threading
# has the made Standard's size chosen, Pitch and X1 filled from it, and OK
# saves the thread; a made Size of the other Side is the same one of the
# panel's; an operation edited is filled with nothing.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-threading-made-default-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-threading-made-default.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
# The made defaults this test makes are used (the library turns them off).
export MITCAD_PANEL_DEFAULTS=1
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-threading-made-default.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-threading-made-default.json" --save "$WORK/cam-threading-made-default.mitcad" \
  > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-threading-made-default.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM threading made default driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the made Standard's size, Pitch and X1 filled and saved, an edit filled with nothing"
ui_finish "UI CAM threading: a new Threading starts from its made default Standard"
