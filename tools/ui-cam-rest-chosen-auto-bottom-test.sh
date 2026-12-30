#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/framework/CommandPanel.cpp app/framework/CommandSession.cpp
# check-all sources: core/model-cam/src/document/cam.rs core/model-cam/src/document/cam core/model/src/cam core/model-cam/src/cam
# check-all sources: tools/ui-scripts/cam-rest-chosen-auto-bottom.mitcad-ui
# check-all sources: tools/ui-scripts/cam-rest-chosen-auto-bottom.json tools/cli/tests/cam_auto_bottom.json
# A Chosen Operation rest without areas of its own (mitcad#2915, follow-up
# of mitcad#2821; app/COMMANDS.md "The CNC group"), the input script
# tools/ui-scripts/cam-rest-chosen-auto-bottom.mitcad-ui on the plate of
# tools/cli/tests/cam_auto_bottom.json with a roughing of the pocket's
# floor stopped short and a rest machining following it with no areas
# (tools/ui-scripts/cam-rest-chosen-auto-bottom.json): the rest's panel
# shows Bottom Auto (-4 mm), the floor of the chosen operation's areas that
# its toolpath cuts to, and Generate cuts it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-rest-chosen-auto-bottom-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-rest-chosen-auto-bottom.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-rest-chosen-auto-bottom.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/cli/tests/cam_auto_bottom.json" --save "$WORK/plate.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the plate"; exit 1; }
"$CLI" run "$here/ui-scripts/cam-rest-chosen-auto-bottom.json" --open "$WORK/plate.mitcad" \
  --save "$WORK/cam-rest-chosen-auto-bottom.mitcad" > "$WORK/cli-saved.log" 2>&1 ||
  { cat "$WORK/cli-saved.log"; ui_fail "mitcad-cli: the roughing and the rest"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-rest-chosen-auto-bottom.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM rest chosen Auto Bottom driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "a Chosen Operation rest without areas shows Bottom Auto (-4 mm) and generates"
ui_finish "UI CAM rest chosen Auto Bottom: a rest without areas shows the chosen operation's floor as its Auto Bottom"
