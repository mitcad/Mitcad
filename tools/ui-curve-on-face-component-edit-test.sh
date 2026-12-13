#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/CurveOnFaceInsert.cpp app/framework/CommandSessionHover.cpp core/model/src/features/curve_on_face.rs app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/curve-on-face-component-edit.mitcad-ui tools/ui-scripts/curve-on-face-component-edit.json
# Curve on Face on a face of its own component, edited again (mitcad#4559),
# through the real UI: the shared input script
# tools/ui-scripts/curve-on-face-component-edit.mitcad-ui (also run by
# tools/ui-windows-curve-on-face-component-edit-test.ps1) on a placed,
# active component's block with a five-point curve on its top, both ends
# held Tangent, that mitcad-cli makes
# (tools/ui-scripts/curve-on-face-component-edit.json). The curve reopened
# from the timeline shows its points where the occurrence shows the top;
# an inner point dragged there and kept with OK, reopened, two more
# dragged and kept, reopened again with them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-curve-on-face-component-edit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-curve-on-face-component-edit.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/curve-on-face-component-edit.mitcad-ui
design=$work/curve-on-face-component-edit.mitcad
"$cli" run "$here/ui-scripts/curve-on-face-component-edit.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'curve-on-face-component-edit driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Curve on Face: loaded 5 points, start tangent, end tangent' 'the edit reopened with the five points and both held ends'
ui_expect_log 'Curve on Face: point 3 dragged to ' 'an inner point was dragged in the reopened edit'
ui_expect_log 'Curve on Face: point 2 dragged to ' 'another inner point was dragged after reopening again'
ui_expect_log 'Curve on Face: point 4 dragged to ' 'the third inner point was dragged after reopening again'
ui_expect_log 'Edited F5' 'the dragged points were kept with OK'
ui_expect_log 'TestDriver: done' 'Curve on Face reopened on its own component'"'"'s face (mitcad#4559): every step of the script'
ui_finish 'UI curve-on-face-component-edit'
