#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/framework/CommandSessionHover.cpp core/model/src/features/curve_on_face.rs core/model/src/document/datums.rs geometry/src/curve_on_face.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/curve-on-face-snap.mitcad-ui tools/ui-scripts/curve-on-face-snap.json
# Curve on Face's held ends marked where the model holds them, and its
# first or last point snapped onto a curve's end (mitcad#4413) through the
# real UI: the shared input script tools/ui-scripts/curve-on-face-snap.mitcad-ui
# (also run by tools/ui-windows-curve-on-face-snap-test.ps1) on a block
# with two curves on its top that mitcad-cli makes
# (tools/ui-scripts/curve-on-face-snap.json). The start held Tangent to one
# curve is marked at that curve's end and back at its click once Free; the
# last point dragged onto the other curve's start snaps there, Coincident,
# then Tangent; OK adds it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-curve-on-face-snap-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-curve-on-face-snap.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/curve-on-face-snap.mitcad-ui
design=$work/curve-on-face-snap.mitcad
"$cli" run "$here/ui-scripts/curve-on-face-snap.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'curve-on-face-snap driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Curve on Face Start Target: 1 ' 'the start was held at the other curve'
ui_expect_log 'Curve on Face: point 3 snapped onto ' 'the last point snapped onto the other curve'
ui_expect_log 'Added curve on face through 3 points, end tangent' 'the curve was added with its snapped end held Tangent'
ui_expect_log 'TestDriver: done' 'Curve on Face held ends and snapped ends (mitcad#4413): every step of the script'
ui_finish 'UI curve-on-face-snap'
