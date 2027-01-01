#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/features/curve_runs.rs core/model/src/features/blend_curve.rs
# check-all sources: core/model-api/src/sketch_curve_ends.rs
# check-all sources: tools/ui-scripts/blend-curve-runs.mitcad-ui tools/ui-scripts/blend-curve-runs.json
# Blend Curve between two runs of one Intersection Curve (mitcad#8128, GitHub
# mitcad/Mitcad#2153) through the real UI: the shared input script
# tools/ui-scripts/blend-curve-runs.mitcad-ui on a plane's section of two
# surfaces that mitcad-cli makes (tools/ui-scripts/blend-curve-runs.json). The
# hover's marker, the click's, the blend added and its edit agree on the ends
# that face each other; a click on the other end moves a pick there.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-blend-curve-runs-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-blend-curve-runs.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/blend-curve-runs.mitcad-ui
design=$work/blend-curve-runs.mitcad
"$cli" run "$here/ui-scripts/blend-curve-runs.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'blend-curve-runs driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Blend Curve between two runs (mitcad#8128): every step of the script'
ui_finish 'UI blend-curve-runs'
