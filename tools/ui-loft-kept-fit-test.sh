#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/LoftEnds.cpp app/commands/SurfaceCommands.cpp
# check-all sources: core/model/src/features/loft.rs geometry/src/loft.cpp tools/cli
# check-all sources: tools/ui-scripts/loft-kept-fit.mitcad-ui tools/ui-scripts/loft-kept-fit.json
# The Loft panel keeps a Direction end's fit to the imported surface
# (mitcad#2885) through the real UI: a loft of whole circles with a
# Direction start fitted by quarters, as the .f3d import makes it, edited
# in the panel (Takeoff Weight 1.5, OK) keeps `"fit": "quarters"` and has
# the volume of the same loft built at weight 1.5. The input script
# tools/ui-scripts/loft-kept-fit.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/loft-kept-fit.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-loft-kept-fit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-loft-kept-fit.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/loft-kept-fit.mitcad-ui
design=$work/loft-kept-fit.mitcad
"$cli" run "$here/ui-scripts/loft-kept-fit.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'loft kept fit driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Edited F4' 'the loft with a fitted Direction start edited in the panel'
ui_expect_log 'TestDriver: done' 'its fit kept and its volume that of the same loft at the new weight'
ui_finish 'UI loft kept fit'
