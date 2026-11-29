#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/view/MiddleHomeClick.hpp app/view/Navigation.hpp
# check-all sources: app/view/ViewController.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/view-middle-home.mitcad-ui tools/ui-scripts/view-arrow-keys.json
# A middle-button double-click shows the home view (mitcad#2663, GitHub
# mitcad/Mitcad#762) through the real UI, the input script
# tools/ui-scripts/view-middle-home.mitcad-ui on a block that mitcad-cli
# makes (tools/ui-scripts/view-arrow-keys.json): after a zoom and a pan
# away the double-click gives the camera Home gives, without and with a
# home view saved in the design, and a picked face stays picked; a single
# middle click leaves the camera, middle drags with and without keys pan
# and orbit as before in the Middle pan and Middle orbit schemes, and a
# Shift + middle double-click is no home view.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-view-middle-home-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-view-middle-home.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/view-middle-home.mitcad-ui
"$cli" run "$here/ui-scripts/view-arrow-keys.json" --save "$work/block.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/block.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'middle double-click driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'a middle-button double-click gives the home view, the other middle gestures as before'
ui_finish 'UI middle-button double-click shows the home view'
