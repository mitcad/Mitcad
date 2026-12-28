#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SilhouetteCurveCommand.cpp core/model/src/features/silhouette_curve.rs geometry/src/face_outline.cpp geometry/src/isocline_fit.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/silhouette-curve.mitcad-ui tools/ui-scripts/silhouette-curve.json
# Silhouette Curve's panel (mitcad#7003) through the real UI: the shared
# input script tools/ui-scripts/silhouette-curve.mitcad-ui (also run by
# tools/ui-windows-silhouette-curve-test.ps1 and
# tools/ui-macos-silhouette-curve-test.sh) on a lying cylinder that
# mitcad-cli makes (tools/ui-scripts/silhouette-curve.json). The side and the
# Z axis picked, a draft angle of 3 degrees, Flip, OK; reopened, the angle
# back to 0, OK.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-silhouette-curve-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-silhouette-curve.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/silhouette-curve.mitcad-ui
design=$work/silhouette-curve.mitcad
"$cli" run "$here/ui-scripts/silhouette-curve.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'silhouette-curve driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Added silhouette curve on 1 face(s) or bod(ies), draft angle 3 deg, flipped' 'the flipped curve at 3 degrees was added'
ui_expect_log 'Edited F2' 'the reopened curve was set back to the silhouette'
ui_expect_log 'TestDriver: done' 'Silhouette Curve (mitcad#7003): every step of the script'
ui_finish 'UI silhouette-curve'
