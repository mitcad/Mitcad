#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamTurning.cpp app/framework/PanelDefaults.cpp app/framework/CommandSession.cpp
# check-all sources: tools/cli tools/ui-scripts/cam-turning-made-side.mitcad-ui
# check-all sources: tools/ui-scripts/cam-turning-made-side.json
# Turning with Side Bore made default (mitcad#6329, app/COMMANDS-3.md "Make
# Default"), the input script tools/ui-scripts/cam-turning-made-side.mitcad-ui
# on a tube turned on a lathe (tools/ui-scripts/cam-turning-made-side.json): a
# new Threading starts with the inside threading tool and OK saves the
# operation with it; a new Turn Roughing starts with the boring bar.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-turning-made-side-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-turning-made-side.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
# The made defaults this test makes are used (the library turns them off).
export MITCAD_PANEL_DEFAULTS=1
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-turning-made-side.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-turning-made-side.json" --save "$WORK/cam-turning-made-side.mitcad" \
  > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-turning-made-side.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM turning made default Side driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Bore made default: the inside threading tool saved, the boring bar for Turn Roughing"
ui_finish "UI CAM turning: a new operation starts with the tool of its made default Side"
