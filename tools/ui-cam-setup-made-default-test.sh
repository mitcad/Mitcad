#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/MainWindowCamTurning.cpp app/framework/PanelDefaults.cpp
# check-all sources: app/framework/CommandSession.cpp core/model/src/cam/setup_post.rs tools/cli
# check-all sources: tools/ui-scripts/cam-setup-made-default.mitcad-ui
# check-all sources: tools/ui-scripts/cam-setup-made-default.json
# New Setup's made default Controller and Program Units (mitcad#6328,
# app/COMMANDS.md "New Setup's made default Controller and Program Units"),
# the input script tools/ui-scripts/cam-setup-made-default.mitcad-ui on a
# millimeter design without setups
# (tools/ui-scripts/cam-setup-made-default.json): a new setup starts with
# both and saves them, the last setup's own come first, a lathe does not
# take a mill's controller, and Machine and turning's Geometry offer no
# Make Default.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-setup-made-default-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-setup-made-default.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
# The made defaults this test makes are used (the library turns them off).
export MITCAD_PANEL_DEFAULTS=1
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-setup-made-default.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-setup-made-default.json" --save "$WORK/cam-setup-made-default.mitcad" \
  > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-setup-made-default.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM setup made default driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the made Controller and Program Units shown and saved, no Make Default on Machine and Geometry"
ui_finish "UI CAM setup: a new setup starts from its made default Controller and Program Units"
