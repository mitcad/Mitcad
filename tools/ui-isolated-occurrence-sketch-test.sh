#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindow.hpp app/MainWindowParameterPicks.cpp
# check-all sources: app/browser/SketchPlace.cpp app/browser/SketchPlace.hpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/framework/DocumentSession.hpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/isolated-occurrence-sketch.mitcad-ui tools/ui-scripts/isolated-occurrence-sketch.json
# check-all sources: app/browser/ComponentOrigin.cpp app/browser/ComponentOrigin.hpp app/MainWindowOrigin.cpp
# check-all sources: core/model/src/document/sketch_places.rs core/model/src/document/display.rs
# check-all sources: core/model-api/src/sketch_places.rs
# A sketch made on an isolated occurrence of a component placed three
# times (mitcad#4455, Cloud #1731) through the real UI, the input script
# tools/ui-scripts/isolated-occurrence-sketch.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/isolated-occurrence-sketch.json):
# Bolt:2 isolated, a circle sketched on its box and Finish Sketch: the
# sketch stays drawn on Bolt:2, also after Unisolate, and Extrude takes the
# circle's area there. Then (mitcad#4478) a sketch on Bolt's XZ origin
# plane, drawn at Bolt:2 under Isolate, kept there with the design: after
# Save, close and Open it is drawn and edited on Bolt:2 again. The same
# steps run on Windows (tools/ui-windows-isolated-occurrence-sketch-test.ps1)
# and macOS (tools/ui-macos-isolated-occurrence-sketch-test.sh).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-isolated-occurrence-sketch-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-isolated-occurrence-sketch.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_WORK=$work
# Where a click picks the origin's planes (mitcad#4478, as
# ui-component-origin-test.sh).
export MITCAD_LOG_PICKS=1
"$cli" run "$here/ui-scripts/isolated-occurrence-sketch.json" --save "$work/bolts.mitcad" \
  > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli'
}
ui_start_display
export MITCAD_TEST_INPUT=$here/ui-scripts/isolated-occurrence-sketch.mitcad-ui
ui_start_app --ui=qt --no-mcp --open "$work/bolts.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'isolated occurrence sketch driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Sketches placed: F2 at O2' 'the finished sketch drawn on the isolated occurrence'
ui_expect_log "Origin drawn: Bolt's at O2, the root's pale" 'the origin drawn on the isolated occurrence'
ui_expect_log 'Sketch Sketch2 kept at O2' 'the origin-plane sketch kept where it was made'
ui_expect_log 'TestDriver: done' 'the sketches drawn and edited on the isolated occurrence, also after Open'
ui_finish 'UI sketch on an isolated occurrence'
