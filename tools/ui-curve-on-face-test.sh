#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp core/model/src/features/curve_on_face.rs geometry/src/curve_on_face.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/curve-on-face.mitcad-ui tools/ui-scripts/curve-on-face.json
# Curve on Face (mitcad#3532) through the real UI: the shared input script
# tools/ui-scripts/curve-on-face.mitcad-ui (also run by
# tools/ui-windows-curve-on-face-test.ps1 and
# tools/ui-macos-curve-on-face-test.sh) on a block that mitcad-cli makes
# (tools/ui-scripts/curve-on-face.json). Fit points clicked on its top, one
# taken out by a click on it and another added; OK adds the curve on the
# top; reopened with its points. A second curve over the front side and the
# top, two faces of the block (mitcad#4640).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-curve-on-face-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-curve-on-face.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/curve-on-face.mitcad-ui
design=$work/curve-on-face.mitcad
"$cli" run "$here/ui-scripts/curve-on-face.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'curve-on-face driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Curve on Face: point 2 taken out, 2 left' 'a click on a point took it out'
ui_expect_log 'Added curve on face through 3 points' 'the curve was added through its three points'
ui_expect_log 'Added curve on 2 faces through 3 points' 'a curve over two faces was added (mitcad#4640)'
ui_expect_log 'TestDriver: done' 'Curve on Face (mitcad#3532): every step of the script'
ui_finish 'UI curve-on-face'
