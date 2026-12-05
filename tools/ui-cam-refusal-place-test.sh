#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/MainWindow.cpp app/MainWindowNoticeHover.cpp
# check-all sources: app/framework/MessageBand.cpp app/framework/MessageLog.cpp app/framework/NoticePlaces.hpp
# check-all sources: app/framework/UserText.hpp core/cam/src/ops core/model/src/document/cam.rs
# check-all sources: core/model/src/document/cam tools/cli
# check-all sources: tools/ui-scripts/cam-refusal-place.mitcad-ui tools/ui-scripts/cam-refusal-place.json
# A CAM refusal's place painted on hover (mitcad#3273, after mitcad#3079;
# app/COMMANDS.md "A CAM refusal's place on hover"), the input script
# tools/ui-scripts/cam-refusal-place.mitcad-ui on a design mitcad-cli makes
# (tools/ui-scripts/cam-refusal-place.json): an open edge's Contour cut
# outside whose tangential extension would cut into a step of the part.
# Generate refuses it in words, the status line and the message band with
# no coordinates; the pointer over the message band's text paints the
# point where the tool would first cut in, and leaving it paints none. The
# screenshot (cam-refusal-place-band.png) shows the highlight.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-refusal-place-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-refusal-place.XXXXXX")
SHOTS=${MITCAD_UI_LOG_DIR:-$WORK}/cam-refusal-place-shots
mkdir -p "$SHOTS"
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_SHOTS=$SHOTS
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-refusal-place.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-refusal-place.json" --save "$WORK/cam-refusal-place.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$WORK/cam-refusal-place.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM refusal place driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'CAM generate failure places: point ' "the refusal's place kept apart from its words"
ui_expect_log 'Notice hover highlighted: message band: point ' "the message band paints the refusal's place"
ui_expect_log 'TestDriver: done' "the refused Contour's place painted while the pointer is over its message"
ui_finish "UI CAM refusal place: a refused open-outline Contour's place painted on hover of its message"
