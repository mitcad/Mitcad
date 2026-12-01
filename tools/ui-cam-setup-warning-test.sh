#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/MainWindow.cpp app/framework/Command.hpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp app/framework/MessageBand.cpp
# check-all sources: core/model/src/document/cam.rs core/model/src/document/cam tools/cli
# check-all sources: tools/ui-scripts/cam-setup-warning.mitcad-ui tools/ui-scripts/cam-turning.json
# A CAM setup that cannot be machined says why (mitcad#2837, app/COMMANDS.md
# "Turning in the CNC group"), the input script
# tools/ui-scripts/cam-setup-warning.mitcad-ui on a block turned on a lathe
# (tools/ui-scripts/cam-turning.json): New Setup and Edit Setup warn under
# their inputs with OK enabled while the bar is too short or the stock body
# misses the spindle axis's plane, and take the warning away for a bar long
# enough; OK keeps such a setup and the message band names it after the
# panel's "Done."; Cancel and a valid setup post no warning.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-setup-warning-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-setup-warning.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-setup-warning.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-turning.json" --save "$WORK/cam-setup-warning.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-setup-warning.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM setup warning driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "setup warnings in New Setup and Edit Setup, OK kept, the band named the setup"
ui_finish "UI CAM setup warning: the panel's warning and the band's after OK"
