#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp core/model/src/features/offset_curve.rs geometry/src/curve_on_face.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/offset-curve.mitcad-ui tools/ui-scripts/offset-curve.json
# Offset Curve's panel (mitcad#3701, follow-up of mitcad#3532) through the
# real UI: the shared input script tools/ui-scripts/offset-curve.mitcad-ui
# (also run by tools/ui-windows-offset-curve-test.ps1 and
# tools/ui-macos-offset-curve-test.sh) on a cylinder with a circle round its
# side that mitcad-cli makes (tools/ui-scripts/offset-curve.json). The
# circle and the side picked in the view, Flip both ways, a distance the
# side cannot hold refused in words, OK; reopened, flipped back, OK.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-offset-curve-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-offset-curve.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/offset-curve.mitcad-ui
design=$work/offset-curve.mitcad
"$cli" run "$here/ui-scripts/offset-curve.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'offset-curve driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Offset Curve: Flip = on' 'Flip took the other side'
ui_expect_log 'runs off the face: the face cannot hold the curve at that distance on that side' 'a distance the face cannot hold was refused in words'
ui_expect_log 'Added offset curve, 5 along the face, flipped' 'the flipped curve was added'
ui_expect_log 'Edited F3' 'the reopened curve was flipped back'
ui_expect_log 'TestDriver: done' 'Offset Curve (mitcad#3701): every step of the script'
ui_finish 'UI offset-curve'
